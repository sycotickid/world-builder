import { invoke } from "@tauri-apps/api/core";
import type { EngineAPI, EngineInfo, LayerId, WorldConfig, WorldSummary } from "./index";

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

  createNoiseWorld(config: WorldConfig): Promise<WorldSummary> {
    return invoke<WorldSummary>("create_noise_world", { config });
  }

  tileUrl(worldId: string, layer: LayerId): string {
    return `${this.tileBase}/${worldId}/${encodeURIComponent(layer)}/{z}/{x}/{y}.png`;
  }
}
