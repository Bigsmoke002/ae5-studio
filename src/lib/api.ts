import { isTauriRuntime, tauriApi, type Ae5Api } from "./tauri";

/** Im Browser (ohne Karte) laeuft eine nachgestellte Karte, damit man die Oberflaeche ansehen kann. */
export const api: Ae5Api = isTauriRuntime() ? tauriApi : (await import("./mock")).mockApi;
