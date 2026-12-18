import { invoke } from "@tauri-apps/api/core";
import type { EngineAPI, EngineInfo, LayerId } from "./index";

/**
 * Custom URI schemes are exposed differently per webview: WebView2 (Windows) and Android
 * map `world://` to `http://world.localhost/`; WKWebView/WebKitGTK use `world://localhost/`.
 */
function schemeBase(scheme: string): string {
  const windowsLike = /Windows|Android/i.test(navigator.userAgent);
  return windowsLike ? `http://${scheme}.localhost` : `${scheme}://localhost`;
}

export class NativeEngine implements EngineAPI {
  private readonly tileBase = schemeBase("world");

  info(): Promise<EngineInfo> {
    return invoke<EngineInfo>("engine_info");
  }

  tileUrl(layer: LayerId): string {
    return `${this.tileBase}/${layer}/{z}/{x}/{y}.png`;
  }
}
