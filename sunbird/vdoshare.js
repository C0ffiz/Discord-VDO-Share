// @description Faz o botão "Compartilhar tela" do Discord transmitir pelo VDO.Ninja, em segundo plano (não usa o Go Live do Discord). Também: /vdoshare.
// @version 2.1.0
// @author C0ffiz
// @platform windows-x86_64
// @permissions native

// VDOShare para o Discord Phoenix com Sunbird. https://github.com/C0ffiz/Discord-VDO-Share/tree/main/sunbird
// Licença: Open Software License 3.0 (veja LICENSE.md).
// Módulo nativo (código em nativo/vdoshare_nativo.rs): troca só a janela "indisponível na sua região" por um aviso a este plugin
// e controla um Chrome/Edge sem janela, que captura e transmite. Sem o módulo, o Discord volta a mostrar a janela dele.

const LIB_URL = "https://raw.githubusercontent.com/C0ffiz/Discord-VDO-Share/main/sunbird/vdoshare_nativo.dll";
const LIB_SHA256 = "fd6bad333817436069036db5acf88339544ab50b6026e431450878f1952354cc"; // só carrega o arquivo com este hash

const settings = phoenix.settings.define({
  resolution: { type: "select", title: "Resolução", default: "1080", options: [{ label: "720p", value: "720" }, { label: "1080p", value: "1080" }, { label: "1440p", value: "1440" }] },
  fps: { type: "number", title: "Quadros por segundo", default: 60 },
  bitrate: { type: "number", title: "Qualidade máxima (kbps)", default: 8000 },
  streamId: { type: "text", title: "ID fixo da transmissão", description: "Mantém sempre o mesmo link. Vazio: um link novo a cada vez.", default: "" },
  appId: { type: "text", title: "Application ID do Discord", description: "Mostra no seu perfil que você está ao vivo, com o botão para assistir. Vazio: não mostra.", default: "" },
});

/*PAGINA*/
// Roda dentro do navegador invisível: captura a tela e publica no VDO.Ninja.
async function pagina(cfg) {
  const s = window.__vdo = { vivo: false, espectadores: 0, fim: null };
  const codigo = await (await fetch("https://cdn.jsdelivr.net/npm/@vdoninja/sdk@1.6.2/vdoninja-sdk.min.js")).text();
  const hash = [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(codigo)))].map(b => b.toString(16).padStart(2, "0")).join("");
  if (hash !== "5b2f9f0800c398026e4ca92cda40a0a01069b42d6f4c504dfbcb9027e97a0934") throw new Error("SDK do VDO.Ninja diferente do esperado");
  const mod = { exports: {} };
  new Function("module", "exports", "define", codigo)(mod, mod.exports, undefined);
  const SDK = mod.exports.VDONinjaSDK || mod.exports;
  const midia = cfg.teste ? cfg.teste() : await navigator.mediaDevices.getDisplayMedia({
    video: { width: { ideal: Math.round(cfg.altura * 16 / 9) }, height: { ideal: cfg.altura }, frameRate: { ideal: cfg.fps } },
    audio: cfg.som ? { echoCancellation: false, noiseSuppression: false, autoGainControl: false } : false, systemAudio: cfg.som ? "include" : "exclude",
  });
  const video = midia.getVideoTracks()[0];
  video.contentHint = "motion";
  video.addEventListener("ended", () => { s.fim = "a janela ou tela transmitida foi fechada"; });
  const vdo = new SDK({ salt: "vdo.ninja" }), quem = new Set();
  vdo.addEventListener("peerConnected", e => { if (e.detail?.uuid) quem.add(e.detail.uuid); s.espectadores = quem.size; });
  vdo.addEventListener("peerDisconnected", e => { quem.delete(e.detail?.uuid); s.espectadores = quem.size; });
  await vdo.connect();
  await vdo.publish(midia, { streamID: cfg.id, media: { video: { codec: "h264", maxBitrate: cfg.kbps + "kbps" }, audio: { maxBitrate: "128kbps" } } });
  s.vivo = true;
  const r = video.getSettings();
  return `${r.width}x${r.height}@${Math.round(r.frameRate)} som=${midia.getAudioTracks().length}`;
}
/*FIM*/

let page = null, lib = null, live = null, busy = false, off = false, seq = 0;
const waiting = new Map();
const native = (name, arg = "") => phoenix.native.call(lib, name, arg);
const randomId = n => Array.from({ length: n }, () => "abcdefghijkmnpqrstuvwxyz23456789"[Math.floor(Math.random() * 32)]).join("");
const viewerUrl = (id, kbps) => `https://vdo.ninja/?view=${id}&codec=h264&bitrate=${kbps}&stereo&waittimeout=0&waitmessage=${encodeURIComponent("A transmissão vai começar em instantes...")}`;

function pump() { for (const m of JSON.parse(native("ler") || "[]")) { const done = waiting.get(m.id); if (done) { waiting.delete(m.id); done(m); } } }

async function cdp(method, params, session, timeout = 15000) {
  const id = ++seq, end = Date.now() + timeout;
  let answer = null;
  waiting.set(id, m => { answer = m; });
  if (native("enviar", JSON.stringify({ id, method, params, sessionId: session })) !== "ok") { waiting.delete(id); throw new Error("o navegador fechou"); }
  while (!answer) {
    pump();
    if (answer) break;
    if (Date.now() > end) { waiting.delete(id); throw new Error("o navegador não respondeu"); }
    await phoenix.sleep(40);
  }
  if (answer.error) throw new Error(answer.error.message);
  return answer.result;
}

async function evaluate(session, expression, timeout) {
  const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true }, session, timeout);
  if (r.exceptionDetails) throw new Error((r.exceptionDetails.exception?.description || r.exceptionDetails.text).split("\n")[0]);
  return r.result.value;
}

async function start({ source, sound }) {
  if (live || busy) return null;
  busy = true;
  try {
    const altura = Number(settings.resolution) || 1080, fps = Math.min(144, Math.max(5, Math.round(settings.fps) || 60)), kbps = Math.min(50000, Math.max(500, Math.round(settings.bitrate) || 8000));
    const id = String(settings.streamId || "").replace(/[^A-Za-z0-9_]/g, "") || randomId(14), largura = Math.round(altura * 16 / 9);
    // Uma janela é escolhida pelo título; aspas não passam na linha de comando, então usa o maior trecho sem elas.
    const titulo = source && source.split('"').sort((a, b) => b.length - a.length)[0].trim();
    const args = [source ? `--auto-select-desktop-capture-source=${titulo}` : "--use-fake-ui-for-media-stream", `--window-size=${largura},${altura}`, `--screen-info={${largura}x${altura}}`,
      "--lang=en-US", "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--disable-background-networking", "--disable-component-update", "--autoplay-policy=no-user-gesture-required"];
    const opened = native("abrir", [profile, ...args].join("\n"));
    if (!opened.startsWith("ok")) throw new Error(opened.replace(/^erro /, ""));
    const target = (await cdp("Target.getTargets", {})).targetInfos.find(t => t.type === "page");
    const session = (await cdp("Target.attachToTarget", { targetId: target.targetId, flatten: true })).sessionId;
    await cdp("Page.navigate", { url: "https://vdo.ninja/robots.txt" }, session, 20000);
    for (let i = 0; i < 100 && !(await evaluate(session, "location.host === 'vdo.ninja' && document.readyState === 'complete'")); i++) await phoenix.sleep(100);
    const info = await evaluate(session, `(${pagina})(${JSON.stringify({ id, altura, fps, kbps, som: !!sound && !source })})`, 40000);
    phoenix.log.info(`ao vivo: ${info}`);
    live = { session, url: viewerUrl(id, kbps), at: Date.now(), viewers: 0, name: source || "Tela inteira" };
    phoenix.ui.copy(live.url);
    phoenix.ui.toast(`🔴 Você está ao vivo${sound && !source ? ", com o som do PC" : ", sem som"}. O link para assistir foi copiado.`);
    const app = String(settings.appId || "").trim();
    if (/^\d{15,22}$/.test(app)) native("presenca_definir", app + "\n" + JSON.stringify({ type: 3, details: "Compartilhando a tela", state: "Clique em \"Assistir Transmissão\"", timestamps: { start: live.at }, buttons: [{ label: "Assistir Transmissão", url: live.url }] }));
    watch(live);
    return live.url;
  } catch (error) {
    native("fechar");
    phoenix.log.error(String(error));
    phoenix.ui.toast(`VDOShare: não foi possível transmitir (${error.message}).`);
    return null;
  } finally { busy = false; }
}

async function watch(current) {
  while (live === current && !off) {
    await phoenix.sleep(2000);
    if (live !== current) return;
    try {
      const s = JSON.parse(await evaluate(current.session, "JSON.stringify(window.__vdo)"));
      if (s.fim) return stop(s.fim);
      if (s.espectadores > current.viewers) phoenix.ui.toast(`👀 Assistindo: ${s.espectadores}`);
      current.viewers = s.espectadores;
    } catch { if (live === current) return stop("o navegador fechou"); }
  }
}

function stop(reason) {
  if (!live) return;
  live = null;
  waiting.clear();
  native("fechar");
  native("presenca_definir", "");
  phoenix.ui.toast(reason ? `Transmissão encerrada: ${reason}.` : "Transmissão encerrada.");
}

function openPicker() {
  const windows = JSON.parse(native("janelas") || "[]"), choice = { source: "", sound: false };
  page?.close();
  page = phoenix.ui.openPage({
    title: "Compartilhar tela",
    sections: [
      { type: "select", title: "O que transmitir", value: "", options: [{ label: "Tela inteira", value: "" }, ...windows.map(t => ({ label: t.length > 70 ? t.slice(0, 69) + "…" : t, value: t }))], onChange(v) { choice.source = v; } },
      // Lista em vez de chave: numa página do Sunbird, a chave não muda de posição sozinha.
      { type: "select", title: "Som (só com a tela inteira)", value: "", options: [{ label: "Sem som", value: "" }, { label: "Som do PC, com as vozes da chamada (quem está nela se ouvirá)", value: "sim" }], onChange(v) { choice.sound = v === "sim"; } },
      { type: "buttons", align: "right", buttons: [{ label: "Transmitir ao vivo", primary: true, size: "medium", onPress() { page.close(); if (choice.source && choice.sound) phoenix.ui.toast("Transmitindo sem som: ele só funciona com a tela inteira."); start(choice); } }] },
    ],
  });
}

function openLive() {
  page?.close();
  page = phoenix.ui.openPage({
    title: "🔴 Você está ao vivo",
    sections: [
      { type: "text", title: live.name, text: `${live.viewers === 1 ? "1 pessoa assistindo" : `${live.viewers} pessoas assistindo`} · no ar há ${Math.max(1, Math.round((Date.now() - live.at) / 60000))} min` },
      { type: "buttons", align: "right", buttons: [{ label: "Copiar link", size: "medium", onPress() { phoenix.ui.copy(live.url); phoenix.ui.toast("Link copiado."); } }, { label: "Encerrar transmissão", danger: true, size: "medium", onPress() { page.close(); stop(); } }] },
    ],
  });
}

const clicked = () => { if (busy) return phoenix.ui.toast("Iniciando a transmissão..."); live ? openLive() : openPicker(); };

let profile = "";
(async () => {
  if (!phoenix.native) return phoenix.log.warn("aguardando você permitir o módulo nativo");
  lib = await phoenix.native.load(LIB_URL, LIB_SHA256);
  if (off) return;
  profile = native("perfil");
  let state = JSON.parse(native("estado")), seen = state.cliques;
  if (!state.botao) phoenix.ui.toast("VDOShare: esta versão do Discord mudou o botão. Use /vdoshare.");
  while (!off) {
    await phoenix.sleep(250);
    if (off) return;
    state = JSON.parse(native("estado"));
    if (state.cliques !== seen) { seen = state.cliques; clicked(); }
  }
})().catch(error => { phoenix.log.error(String(error)); });

phoenix.commands.register({
  name: "vdoshare",
  description: "Compartilha a tela pelo VDO.Ninja, ou mostra a transmissão em andamento",
  execute(args, ctx) { if (lib === null) ctx.reply("O módulo do VDOShare ainda não foi carregado. Permita-o em Sunbird > Plugins."); else clicked(); },
});

phoenix.onUnload(() => { page?.close(); if (lib !== null) stop(); off = true; });
