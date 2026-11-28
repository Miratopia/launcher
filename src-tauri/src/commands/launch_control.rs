//! Sérialise les lancements et attend leur arrêt complet avant une nouvelle tentative.
use lighty_launcher::{prelude::*, Loader};
use lighty_launcher::event::{EventReceiveError, EventReceiver, EventTryReceiveError};
use once_cell::sync::Lazy;
use std::sync::{Arc, Mutex};
use tokio::sync::{oneshot, watch};

pub(super) static LAUNCHES: Lazy<LaunchRegistry> = Lazy::new(LaunchRegistry::default);

type StopResult = Option<Result<(), String>>;

pub(super) async fn relay_launch_events(
    mut events: EventReceiver,
    shared_bus: EventBus,
    mut stop: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => break,
            event = events.next() => match event {
                Ok(event) => shared_bus.emit(event),
                Err(EventReceiveError::Lagged { .. }) => continue,
                Err(EventReceiveError::BusDropped) => break,
            },
        }
    }

    // Le suivi du processus peut recevoir InstanceExited avant ce relais.
    // Transmettre les événements déjà en file avant de confirmer l'arrêt.
    loop {
        match events.try_next() {
            Ok(event) => shared_bus.emit(event),
            Err(EventTryReceiveError::Lagged { .. }) => continue,
            Err(EventTryReceiveError::Empty | EventTryReceiveError::BusDropped) => break,
        }
    }
}

#[derive(Default)]
pub(super) struct LaunchRegistry {
    active: Mutex<Option<Arc<LaunchRequest>>>,
}

pub(super) struct LaunchRequest {
    instance_name: String,
    cancelled: watch::Sender<bool>,
    finished: watch::Sender<StopResult>,
    instance: Mutex<Option<VersionBuilder<'static, Loader>>>,
}

pub(super) struct LaunchSession<'a> {
    registry: &'a LaunchRegistry,
    pub request: Arc<LaunchRequest>,
}

impl LaunchRegistry {
    pub fn begin(&self, instance_name: &str) -> Result<LaunchSession<'_>, String> {
        let mut active = self.active.lock().map_err(|_| "Verrou de lancement indisponible")?;
        if active.is_some() {
            return Err("Un lancement ou un jeu est déjà en cours.".to_string());
        }
        let (cancelled, _) = watch::channel(false);
        let (finished, _) = watch::channel(None);
        let request = Arc::new(LaunchRequest {
            instance_name: instance_name.to_string(),
            cancelled,
            finished,
            instance: Mutex::new(None),
        });
        *active = Some(request.clone());
        Ok(LaunchSession { registry: self, request })
    }

    pub async fn cancel(&self, instance_name: &str) -> Result<(), String> {
        let request = self.active.lock()
            .map_err(|_| "Verrou de lancement indisponible")?
            .clone();
        let Some(request) = request else { return Ok(()); };
        if request.instance_name != instance_name {
            return Err("Le modpack demandé n'est pas celui en cours.".to_string());
        }
        let mut finished = request.finished.subscribe();
        request.cancelled.send_replace(true);
        // La commande UI a une borne, mais le lancement reste enregistré tant que
        // le processus n'a pas confirmé sa fin : aucune relance concurrente.
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            loop {
                if let Some(result) = finished.borrow().clone() {
                    return result;
                }
                finished.changed().await.map_err(|_| "Suivi de l'arrêt interrompu")?;
            }
        }).await.map_err(|_| {
            "L'arrêt du jeu n'est pas encore confirmé. Fermez sa fenêtre pour terminer l'arrêt.".to_string()
        })?
    }
}

impl LaunchRequest {
    pub async fn cancelled(&self) {
        let mut cancelled = self.cancelled.subscribe();
        while !*cancelled.borrow() {
            if cancelled.changed().await.is_err() {
                break;
            }
        }
    }

    pub fn set_instance(&self, instance: &VersionBuilder<'static, Loader>) -> Result<(), String> {
        *self.instance.lock().map_err(|_| "Verrou de l'instance indisponible")? = Some(instance.clone());
        Ok(())
    }

    /// Attend l'événement de fin du processus : SIGTERM n'est pas une confirmation d'arrêt.
    pub async fn stop_instance(&self, bus: &EventBus) -> Result<(), String> {
        let instance = self.instance.lock()
            .map_err(|_| "Verrou de l'instance indisponible")?
            .clone();
        let Some(instance) = instance else { return Ok(()); };
        let mut events = bus.subscribe();
        let Some(pid) = instance.get_pid() else { return Ok(()); };
        if let Err(error) = instance.close_instance(pid).await {
            // Un échec du signal ne prouve pas que le processus est terminé.
            // Le registre reste occupé jusqu'à son événement de sortie.
            tracing::warn!(pid, %error, "Le signal d'arrêt du jeu a échoué");
        }
        loop {
            match events.next().await {
                Ok(Event::InstanceExited(event)) if event.pid == pid => return Ok(()),
                Ok(_) | Err(lighty_launcher::event::EventReceiveError::Lagged { .. }) => {},
                Err(error) => return Err(format!("Suivi de l'arrêt du jeu interrompu : {error}")),
            }
        }
    }
}

impl LaunchSession<'_> {
    pub fn finish(self, result: Result<(), String>) {
        // Libérer le registre avant de réveiller la commande Annuler.
        if let Ok(mut active) = self.registry.active.lock() {
            if active.as_ref().is_some_and(|active| Arc::ptr_eq(active, &self.request)) {
                *active = None;
            }
        }
        self.request.finished.send_replace(Some(result));
    }
}

impl Drop for LaunchSession<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.registry.active.lock() {
            if active.as_ref().is_some_and(|active| Arc::ptr_eq(active, &self.request)) {
                *active = None;
            }
        }
        if self.request.finished.borrow().is_none() {
            self.request.finished.send_replace(Some(Err("Le lancement a été interrompu.".to_string())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighty_launcher::event::{InstanceDeletedEvent, InstanceExitedEvent};

    #[tokio::test]
    async fn relay_delivers_terminal_event_when_stopped_before_first_poll() {
        // Le petit tampon impose aussi un résultat Lagged pendant le drainage.
        for capacity in [1, 4] {
            let launch_bus = EventBus::new(capacity);
            let shared_bus = EventBus::new(4);
            let mut received = shared_bus.subscribe();
            let (stop, stopped) = oneshot::channel();
            let relay = relay_launch_events(launch_bus.subscribe(), shared_bus, stopped);
            launch_bus.emit(Event::InstanceDeleted(InstanceDeletedEvent {
                instance_name: "previous".to_string(),
                timestamp: std::time::SystemTime::UNIX_EPOCH,
            }));
            launch_bus.emit(Event::InstanceExited(InstanceExitedEvent {
                pid: 42,
                instance_name: "pack".to_string(),
                exit_code: Some(0),
                timestamp: std::time::SystemTime::UNIX_EPOCH,
            }));

            // Arrêt demandé avant que la tâche puisse relayer le moindre événement.
            stop.send(()).expect("request relay shutdown");
            tokio::time::timeout(std::time::Duration::from_secs(5), tokio::spawn(relay))
                .await.expect("relay shutdown completed").expect("relay task completed");

            if capacity > 1 {
                assert!(matches!(received.try_next(), Ok(Event::InstanceDeleted(_))));
            }
            assert!(matches!(received.try_next(), Ok(Event::InstanceExited(event))
                if event.pid == 42 && event.instance_name == "pack" && event.exit_code == Some(0)));
            assert!(matches!(received.try_next(), Err(EventTryReceiveError::BusDropped)));
        }
    }

    #[tokio::test]
    async fn cancellation_waits_for_cleanup_before_allowing_restart() {
        let registry = LaunchRegistry::default();
        let session = registry.begin("pack").expect("start");
        let cancel = registry.cancel("pack");
        tokio::pin!(cancel);
        tokio::select! {
            result = &mut cancel => panic!("completed before cleanup: {result:?}"),
            _ = session.request.cancelled() => {},
        }
        assert!(registry.begin("pack").is_err());
        session.finish(Ok(()));
        assert!(cancel.await.is_ok());
        assert!(registry.begin("pack").is_ok());
    }

    #[tokio::test]
    async fn cancellation_does_not_stop_another_modpack() {
        let registry = LaunchRegistry::default();
        let session = registry.begin("first").expect("start");
        assert!(registry.cancel("second").await.is_err());
        assert!(!*session.request.cancelled.borrow());
        session.finish(Ok(()));
    }
}
