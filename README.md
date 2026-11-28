# Tauri + Vue + TypeScript

This template should help get you started developing with Vue 3 and TypeScript in Vite. The template uses Vue 3 `<script setup>` SFCs, check out the [script setup docs](https://v3.vuejs.org/api/sfc-script-setup.html#sfc-script-setup) to learn more.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Vue - Official](https://marketplace.visualstudio.com/items?itemName=Vue.volar) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

coucou

## contribute

windows only
https://www.mingw-w64.org/

pre install
https://bun.com/docs/installation

install
bun install
bun run install-sccache

commencer a dev
bun run tauri dev

## Vérification des types

`bun run typecheck` régénère les types Nuxt puis vérifie le frontend en mode strict.
Sur Bazzite, exécuter `~/.local/bin/ai-check bun run typecheck`.
Le contexte de types utilisé est `.nuxt/tsconfig.app.json`, généré par Nuxt ;
ne pas utiliser directement le cache de compilation sous `node_modules/.cache/nuxt`.

## Publication

Le workflow `publish` construit les plateformes en parallèle, puis publie le
manifeste de mise à jour une seule fois lorsque tous les fichiers sont prêts.
Le paramètre optionnel `finalize_tag` (par exemple `app-v0.2.19`) permet de
reprendre cette dernière étape sans recompiler ni changer le numéro de version.
