import init, { start_panel } from './app.js';

await init({ module_or_path: new URL('app_bg.wasm', import.meta.url) });
start_panel();
