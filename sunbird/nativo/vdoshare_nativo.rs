//! Módulo nativo do VDOShare para o Sunbird (Windows x64).
//! 1. Troca a janela "Compartilhamento de tela indisponível" (só o caso "bloqueado na sua região") por um aviso ao plugin.
//!    O Go Live do Discord nunca é chamado. Sem este módulo, a janela original volta a aparecer.
//! 2. Abre um Chrome/Edge sem janela, controlado por pipes privados, que morre junto com o Discord.
//! 3. Captura o som do PC sem o Discord (ou só de um programa) e entrega à página, pela captura por processo do Windows.
//! 4. Mantém o Rich Presence pelo canal local oficial do Discord (discord-ipc) deste mesmo processo.
#![allow(non_snake_case, clippy::missing_safety_doc)]
use std::{collections::VecDeque, ffi::c_void, fs::File, io::{Read, Write}, os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle}}, path::PathBuf, ptr, slice, sync::{atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::SeqCst}, mpsc, Arc, Mutex, MutexGuard, PoisonError}, thread, time::Duration};
type P = *mut c_void;
#[repr(C)] pub struct Api { version: u32, context: usize, log: unsafe extern "C" fn(usize, u32, *const u8, usize), hook: unsafe extern "C" fn(usize, P, P, *mut P) -> i32, unhook: unsafe extern "C" fn(usize, P) -> i32 }
type Reply = unsafe extern "C" fn(P, *const u8, usize);
#[repr(C)] struct Sa { len: u32, sd: P, inherit: i32 }
#[repr(C)] struct Si { cb: u32, r: P, desk: P, title: P, x: [u32; 8], show: u16, cb2: u16, r2: P, i: P, o: P, e: P, attrs: P }
#[repr(C)] struct Pi { proc: P, thread: P, pid: u32, tid: u32 }
#[link(name = "kernel32")] extern "system" {
    fn GetModuleHandleW(n: *const u16) -> P; fn GetCurrentProcessId() -> u32; fn CloseHandle(h: P) -> i32; fn CreatePipe(r: *mut P, w: *mut P, sa: *const Sa, n: u32) -> i32; fn SetHandleInformation(h: P, m: u32, f: u32) -> i32;
    fn CreateProcessW(a: *const u16, c: *mut u16, p: P, t: P, inh: i32, f: u32, env: P, dir: *const u16, si: *mut Si, pi: *mut Pi) -> i32; fn CreateJobObjectW(a: P, n: *const u16) -> P; fn SetInformationJobObject(j: P, c: i32, i: *const c_void, n: u32) -> i32; fn AssignProcessToJobObject(j: P, p: P) -> i32; fn TerminateJobObject(j: P, c: u32) -> i32; fn ResumeThread(t: P) -> u32;
    fn InitializeProcThreadAttributeList(l: P, n: u32, f: u32, s: *mut usize) -> i32; fn UpdateProcThreadAttribute(l: P, f: u32, a: usize, v: *const c_void, s: usize, p: P, r: P) -> i32; fn DeleteProcThreadAttributeList(l: P); fn GetNamedPipeServerProcessId(h: P, p: *mut u32) -> i32; fn GetLastError() -> u32;
}
#[link(name = "user32")] extern "system" { fn EnumWindows(f: unsafe extern "system" fn(P, isize) -> i32, l: isize) -> i32; fn IsWindowVisible(h: P) -> i32; fn IsIconic(h: P) -> i32; fn GetWindowTextW(h: P, s: *mut u16, n: i32) -> i32; fn GetWindowLongW(h: P, i: i32) -> i32; fn GetWindow(h: P, c: u32) -> P; fn GetWindowThreadProcessId(h: P, p: *mut u32) -> u32; }
#[link(name = "dwmapi")] extern "system" { fn DwmGetWindowAttribute(h: P, a: u32, v: P, n: u32) -> i32; }

// O Api recebido só vale durante o init: guarda cópias do que se usa depois.
static LOG: AtomicUsize = AtomicUsize::new(0);
static CTX: AtomicUsize = AtomicUsize::new(0);
static ALVO: AtomicUsize = AtomicUsize::new(0);
static CLIQUES: AtomicU32 = AtomicU32::new(0);
struct Nav { job: usize, proc: usize, pid: u32, envia: File }
static NAV: Mutex<Option<Nav>> = Mutex::new(None);
static FILA: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static RPC: Mutex<Option<File>> = Mutex::new(None);
fn tranca<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(PoisonError::into_inner) }
fn log(t: &str) { let f = LOG.load(SeqCst); if f != 0 { unsafe { let g: unsafe extern "C" fn(usize, u32, *const u8, usize) = std::mem::transmute(f); g(CTX.load(SeqCst), 2, t.as_ptr(), t.len()) } } }
fn w(s: &str) -> Vec<u16> { std::ffi::OsStr::new(s).encode_wide().chain([0]).collect() }
fn j(s: &str) -> String { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => o.push(' '), c => o.push(c) } } o.push('"'); o }

// ---------- 1. botão ----------
type Faixa = (usize, usize); // início e tamanho
unsafe fn secoes(b: usize) -> Option<(Faixa, Faixa, Faixa)> {
    let pe = b + *((b + 0x3c) as *const u32) as usize; let n = *((pe + 6) as *const u16) as usize; let o = pe + 24 + *((pe + 20) as *const u16) as usize;
    let acha = |nome: &[u8; 8]| (0..n).map(|i| o + 40 * i).find(|&s| unsafe { &*(s as *const [u8; 8]) } == nome).map(|s| unsafe { (b + *((s + 12) as *const u32) as usize, *((s + 8) as *const u32) as usize) });
    Some((acha(b".text\0\0\0")?, acha(b".rdata\0\0")?, acha(b".pdata\0\0")?))
}
unsafe fn bytes<'a>(f: Faixa) -> &'a [u8] { slice::from_raw_parts(f.0 as *const u8, f.1) }
/// Se há um `lea reg, [rip+x]` terminando em `i`, o endereço que ele carrega.
fn lea(c: &[u8], base: usize, i: usize) -> Option<usize> { if c[i - 1] & 0xc7 == 0x05 && c[i - 2] == 0x8d && c[i - 3] & 0xfb == 0x48 { Some((base + i + 4).wrapping_add(i32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]) as isize as usize)) } else { None } }
/// A função (início, tamanho) que contém o endereço, pela tabela .pdata, que é ordenada.
unsafe fn funcao(b: usize, pdata: Faixa, alvo: usize) -> Option<Faixa> {
    let t = slice::from_raw_parts(pdata.0 as *const [u32; 3], pdata.1 / 12); let r = (alvo - b) as u32; let n = t.partition_point(|e| e[0] != 0 && e[0] <= r); let e = t.get(n.checked_sub(1)?)?;
    (r < e[1]).then(|| (b + e[0] as usize, (e[1] - e[0]) as usize))
}
const TITULO: &[u8] = b"SCREENSHARE_UNAVAILABLE"; const REGIAO: &[u8] = b"SCREENSHARE_UNAVAILABLE_REGION";
/// Só serve a função que monta a janela do bloqueio regional da tela: usa o título e o texto da região,
/// e nada dos outros casos (câmera, "baixe o aplicativo").
unsafe fn confere(f: Faixa, dados: Faixa) -> bool {
    if f.1 > 0x600 || f.1 < 16 { return false; } let c = bytes(f); let d = bytes(dados); let (mut titulo, mut regiao) = (false, false);
    for i in 3..c.len() - 4 { let Some(a) = lea(c, f.0, i) else { continue }; if a < dados.0 || a >= dados.0 + dados.1 { continue; } let t = &d[a - dados.0..];
        if t.starts_with(REGIAO) { regiao = true; } else if t.starts_with(b"SCREENSHARE_UNAVAILABLE_") || t.starts_with(b"CAMERA_UNAVAILABLE") { return false; } else if t.starts_with(TITULO) { titulo = true; } }
    titulo && regiao
}
/// Procura a função pelo que ela faz, não pelo endereço, para continuar valendo em outras versões do Discord.
/// Precisa haver exatamente uma; na dúvida, não mexe em nada.
unsafe fn localiza(b: usize) -> Option<usize> {
    let (texto, dados, pdata) = secoes(b)?; let d = bytes(dados); let mut alvos = Vec::new(); let mut p = 0;
    while let Some(k) = d[p..].iter().position(|&x| x == b'S') { p += k; if d[p..].starts_with(REGIAO) { alvos.push(dados.0 + p); } p += 1; }
    let c = bytes(texto); let mut achou: Option<usize> = None;
    for i in 3..c.len() - 4 { if c[i - 2] != 0x8d { continue; } let Some(a) = lea(c, texto.0, i) else { continue }; if !alvos.contains(&a) { continue; }
        let Some(f) = funcao(b, pdata, texto.0 + i) else { continue }; if achou == Some(f.0) || !confere(f, dados) { continue; } if achou.is_some() { return None; } achou = Some(f.0); }
    achou
}
#[cfg(teste)] #[link(name = "kernel32")] extern "system" { fn LoadLibraryExW(n: *const u16, f: P, x: u32) -> P; }
unsafe extern "C" fn desvio(_janela: P, _cx: P) { CLIQUES.fetch_add(1, SeqCst); }

#[no_mangle] pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
    if api.is_null() || (*api).version != 1 { return 1; }
    CTX.store((*api).context, SeqCst); LOG.store((*api).log as *const () as usize, SeqCst); ALVO.store(0, SeqCst);
    match localiza(GetModuleHandleW(ptr::null()) as usize) {
        Some(f) => { let mut original: P = ptr::null_mut(); let r = ((*api).hook)((*api).context, f as P, desvio as *const () as P, &mut original); if r == 0 { ALVO.store(f, SeqCst); log("botao de compartilhar tela ligado ao VDO.Ninja"); } else { log(&format!("botao: o gancho foi recusado ({r}); fica a janela original")); } }
        None => log("botao: funcao nao encontrada nesta versao do Discord; fica a janela original"),
    }
    0
}
#[no_mangle] pub unsafe extern "C" fn sunbird_native_unload() { LOG.store(0, SeqCst); ALVO.store(0, SeqCst); encerra(); *tranca(&RPC) = None; }

// ---------- 2. navegador sem janela ----------
fn encerra() { cala(); if let Some(n) = tranca(&NAV).take() { unsafe { TerminateJobObject(n.job as P, 0); CloseHandle(n.proc as P); CloseHandle(n.job as P); } } tranca(&FILA).clear(); }
fn navegador() -> Option<PathBuf> {
    let v = |k: &str| std::env::var_os(k).map(PathBuf::from); let (pf, p86, la) = (v("ProgramFiles"), v("ProgramFiles(x86)"), v("LOCALAPPDATA"));
    let chrome = "Google\\Chrome\\Application\\chrome.exe"; let edge = "Microsoft\\Edge\\Application\\msedge.exe";
    [pf.as_ref().map(|p| p.join(chrome)), p86.as_ref().map(|p| p.join(chrome)), la.map(|p| p.join(chrome)), p86.map(|p| p.join(edge)), pf.map(|p| p.join(edge))].into_iter().flatten().find(|p| p.is_file())
}
unsafe fn abre(args: &str, perfil: &str) -> Result<String, String> {
    encerra(); let exe = navegador().ok_or("Chrome ou Edge nao encontrado")?;
    let sa = Sa { len: size_of::<Sa>() as u32, sd: ptr::null_mut(), inherit: 1 }; let (mut r1, mut w1, mut r2, mut w2) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    if CreatePipe(&mut r1, &mut w1, &sa, 1 << 20) == 0 || CreatePipe(&mut r2, &mut w2, &sa, 1 << 20) == 0 { return Err("pipes".into()); }
    SetHandleInformation(w1, 1, 0); SetHandleInformation(r2, 1, 0);
    let mut c = format!("\"{}\" --headless=new --remote-debugging-pipe --remote-debugging-io-pipes={},{} --user-data-dir=\"{}\"", exe.display(), r1 as usize, w2 as usize, perfil);
    for a in args.lines().filter(|a| a.starts_with("--") && !a.contains('"')) { c += &format!(" \"{a}\""); } c += " about:blank";
    let mut n = 0usize; InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut n); let mut l = vec![0u8; n]; let herda = [r1, w2];
    InitializeProcThreadAttributeList(l.as_mut_ptr() as P, 1, 0, &mut n); UpdateProcThreadAttribute(l.as_mut_ptr() as P, 0, 0x20002, herda.as_ptr() as P, size_of_val(&herda), ptr::null_mut(), ptr::null_mut());
    let mut si: Si = std::mem::zeroed(); si.cb = size_of::<Si>() as u32; si.attrs = l.as_mut_ptr() as P; let mut pi: Pi = std::mem::zeroed(); let mut linha = w(&c);
    let job = CreateJobObjectW(ptr::null_mut(), ptr::null()); let mut lim = [0u8; 144]; lim[16..20].copy_from_slice(&0x2000u32.to_le_bytes()); SetInformationJobObject(job, 9, lim.as_ptr() as P, 144);
    // suspenso + STARTUPINFOEX + sem console
    let ok = CreateProcessW(w(&exe.to_string_lossy()).as_ptr(), linha.as_mut_ptr(), ptr::null_mut(), ptr::null_mut(), 1, 0x4 | 0x80000 | 0x0800_0000, ptr::null_mut(), ptr::null(), &mut si, &mut pi); let erro = GetLastError();
    DeleteProcThreadAttributeList(l.as_mut_ptr() as P); CloseHandle(r1); CloseHandle(w2);
    if ok == 0 { CloseHandle(w1); CloseHandle(r2); CloseHandle(job); return Err(format!("nao abriu ({erro})")); }
    if AssignProcessToJobObject(job, pi.proc) == 0 { log("aviso: navegador fora do grupo do Discord"); } ResumeThread(pi.thread); CloseHandle(pi.thread);
    let mut le = File::from_raw_handle(r2); *tranca(&NAV) = Some(Nav { job: job as usize, proc: pi.proc as usize, pid: pi.pid, envia: File::from_raw_handle(w1) }); let meu = job as usize;
    thread::spawn(move || { let (mut b, mut m) = ([0u8; 65536], Vec::new()); while let Ok(k) = le.read(&mut b) { if k == 0 { break; } for &x in &b[..k] { if x == 0 { if !m.windows(ID_SOM.len()).take(4).any(|q| q == ID_SOM.as_bytes()) { let mut f = tranca(&FILA); if f.len() < 512 { f.push_back(String::from_utf8_lossy(&m).into_owned()); } } m.clear(); } else { m.push(x); } } } let mut nav = tranca(&NAV); if nav.as_ref().is_some_and(|n| n.job == meu) { if let Some(n) = nav.take() { unsafe { TerminateJobObject(n.job as P, 0); CloseHandle(n.proc as P); CloseHandle(n.job as P); } } } });
    Ok(exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
}
unsafe extern "system" fn cada(h: P, l: isize) -> i32 {
    let v = &mut *(l as *mut Vec<(String, u32)>); if IsWindowVisible(h) == 0 || IsIconic(h) != 0 || !GetWindow(h, 4).is_null() || GetWindowLongW(h, -20) & 0x80 != 0 { return 1; }
    let mut oculto = 0u32; DwmGetWindowAttribute(h, 14, &mut oculto as *mut _ as P, 4); if oculto != 0 { return 1; }
    let mut b = [0u16; 256]; let n = GetWindowTextW(h, b.as_mut_ptr(), 256); if n > 0 { let t = String::from_utf16_lossy(&b[..n as usize]); let mut p = 0; GetWindowThreadProcessId(h, &mut p); if t != "Program Manager" && !v.iter().any(|x| x.0 == t) { v.push((t, p)); } } 1
}

// ---------- 3. som ----------
#[repr(C)] #[derive(PartialEq, Clone, Copy)] struct Guid(u32, u16, u16, [u8; 8]);
const DESCONHECIDO: Guid = Guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const AGIL: Guid = Guid(0x94ea2b94, 0xe9cc, 0x49e0, [0xc0, 0xff, 0xee, 0x64, 0xca, 0x8f, 0x5b, 0x90]);
const AVISO: Guid = Guid(0x41d949ab, 0x9862, 0x444a, [0x80, 0xf6, 0xc2, 0x61, 0x33, 0x4d, 0xa5, 0xeb]);
const CLIENTE: Guid = Guid(0x1cb9ad4c, 0xdbfa, 0x4c32, [0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2]);
const LEITOR: Guid = Guid(0xc8adbd64, 0xe71e, 0x48a0, [0xa4, 0xde, 0x18, 0x5c, 0x39, 0x5c, 0xd3, 0x17]);
#[repr(C)] struct Blob { vt: u16, x: [u16; 3], n: u32, p: P }
#[link(name = "mmdevapi")] extern "system" { fn ActivateAudioInterfaceAsync(d: *const u16, i: *const Guid, a: *const Blob, h: P, o: *mut P) -> i32; }
#[link(name = "ole32")] extern "system" { fn CoInitializeEx(r: P, f: u32) -> i32; fn CoUninitialize(); }
#[link(name = "kernel32")] extern "system" { fn CreateEventW(a: P, m: i32, i: i32, n: *const u16) -> P; fn SetEvent(h: P) -> i32; fn WaitForSingleObject(h: P, t: u32) -> u32; }
/// Função número `i` da tabela de um objeto COM.
unsafe fn vt(o: P, i: usize) -> usize { *(*(o as *const *const usize)).add(i) }
macro_rules! com { ($o:expr, $i:expr, ($($t:ty),*), $($a:expr),*) => {{ let f: unsafe extern "system" fn(P, $($t),*) -> i32 = std::mem::transmute(vt($o, $i)); f($o, $($a),*) }} }
unsafe fn solta(o: P) { if !o.is_null() { com!(o, 2, (),); } }
/// Aviso de "captura pronta": objeto COM mínimo, com um evento. Fica vivo até as duas pontas o soltarem.
#[repr(C)] struct Pronto { tabela: *const [usize; 4], refs: AtomicU32, evento: usize }
unsafe extern "system" fn p_qi(o: *mut Pronto, i: *const Guid, s: *mut P) -> i32 { if [DESCONHECIDO, AGIL, AVISO].contains(&*i) { (*o).refs.fetch_add(1, SeqCst); *s = o as P; 0 } else { *s = ptr::null_mut(); 0x8000_4002u32 as i32 } }
unsafe extern "system" fn p_mais(o: *mut Pronto) -> u32 { (*o).refs.fetch_add(1, SeqCst) + 1 }
unsafe extern "system" fn p_menos(o: *mut Pronto) -> u32 { let n = (*o).refs.fetch_sub(1, SeqCst) - 1; if n == 0 { CloseHandle((*o).evento as P); drop(Box::from_raw(o)); } n }
unsafe extern "system" fn p_fim(o: *mut Pronto, _op: P) -> i32 { SetEvent((*o).evento as P); 0 }
struct Tabela([usize; 4]); unsafe impl Sync for Tabela {}
fn tabela() -> &'static Tabela { static T: std::sync::OnceLock<Tabela> = std::sync::OnceLock::new(); T.get_or_init(|| Tabela([p_qi as *const () as usize, p_mais as *const () as usize, p_menos as *const () as usize, p_fim as *const () as usize])) }

static SOM: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
const ID_SOM: &str = "\"id\":2000000000"; // respostas das entregas de som, descartadas
fn cala() { if let Some(p) = tranca(&SOM).take() { p.store(true, SeqCst); } }
fn b64(d: &[u8], o: &mut String) { const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; for c in d.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for k in 0..4 { o.push(if k <= c.len() { T[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' }); } } }
/// Captura em PCM 16 bits, estéreo, 48 kHz, incluindo só o processo `pid` e os filhos dele, ou tudo menos eles.
unsafe fn captura(pid: u32, exclui: bool, pare: &AtomicBool, pronto: &mpsc::Sender<Result<(), String>>, mut entrega: impl FnMut(&[u8]) -> bool) -> Result<(), String> {
    let e = |n: &str, r: i32| if r < 0 { Err(format!("{n} 0x{r:08x}")) } else { Ok(()) };
    let evento = CreateEventW(ptr::null_mut(), 0, 0, ptr::null()); let aviso = Box::into_raw(Box::new(Pronto { tabela: &tabela().0, refs: AtomicU32::new(1), evento: evento as usize }));
    let par = [1u32, pid, exclui as u32]; let b = Blob { vt: 65, x: [0; 3], n: 12, p: par.as_ptr() as P }; let mut op: P = ptr::null_mut();
    let r = ActivateAudioInterfaceAsync(w("VAD\\Process_Loopback").as_ptr(), &CLIENTE, &b, aviso as P, &mut op); let ok = r >= 0 && WaitForSingleObject(evento, 5000) == 0;
    let (mut hr, mut cli): (i32, P) = (-1, ptr::null_mut()); if ok { com!(op, 3, (*mut i32, *mut P), &mut hr, &mut cli); } solta(op); p_menos(aviso);
    e("ativar", r)?; e("ativar", hr)?; if cli.is_null() { return Err("ativar".into()); }
    let f: [u16; 9] = [1, 2, 48000, 0, (192000u32 & 0xffff) as u16, (192000u32 >> 16) as u16, 4, 16, 0]; let dados = CreateEventW(ptr::null_mut(), 0, 0, ptr::null()); let mut lei: P = ptr::null_mut();
    let r = (|| { e("iniciar", com!(cli, 3, (i32, u32, i64, i64, *const u16, P), 0, 0x8006_0000, 2_000_000, 0, f.as_ptr(), ptr::null_mut()))?; e("evento", com!(cli, 13, (P), dados))?; e("leitor", com!(cli, 14, (*const Guid, *mut P), &LEITOR, &mut lei))?; e("comecar", com!(cli, 10, (),))?; let _ = pronto.send(Ok(()));
        let mut m: Vec<u8> = Vec::with_capacity(16384);
        while !pare.load(SeqCst) { WaitForSingleObject(dados, 100);
            loop { let mut n = 0u32; if com!(lei, 5, (*mut u32), &mut n) < 0 { return Err("dispositivo de som mudou".to_string()); } if n == 0 { break; }
                let (mut p, mut fl): (*mut u8, u32) = (ptr::null_mut(), 0); if com!(lei, 3, (*mut *mut u8, *mut u32, *mut u32, P, P), &mut p, &mut n, &mut fl, ptr::null_mut(), ptr::null_mut()) < 0 { return Err("leitura".into()); }
                let k = n as usize * 4; if fl & 2 != 0 || p.is_null() { m.resize(m.len() + k, 0); } else { m.extend_from_slice(slice::from_raw_parts(p, k)); } com!(lei, 4, (u32), n); }
            while m.len() >= 7680 { if !entrega(&m[..7680]) { return Ok(()); } m.drain(..7680); } } // 40 ms por vez
        Ok(()) })();
    com!(cli, 11, (),); solta(lei); solta(cli); CloseHandle(dados); r
}
/// `modo`: "sem-discord", "tudo" ou o pid de um programa. `sessao`: a página do navegador que recebe o som.
fn som(modo: &str, sessao: &str) -> String {
    cala(); let (pid, exclui) = match modo { "sem-discord" => (unsafe { GetCurrentProcessId() }, true), "tudo" => (match tranca(&NAV).as_ref() { Some(n) => n.pid, None => return "erro navegador fechado".into() }, true), p => match p.parse() { Ok(p) => (p, false), Err(_) => return "erro modo".into() } };
    let pare = Arc::new(AtomicBool::new(false)); *tranca(&SOM) = Some(pare.clone()); let (tx, rx) = mpsc::channel(); let sessao = j(sessao);
    thread::spawn(move || unsafe { CoInitializeEx(ptr::null_mut(), 0); let mut t = String::new();
        let r = captura(pid, exclui, &pare, &tx, |d| { t.clear(); t.push_str(&format!("{{{ID_SOM},\"method\":\"Runtime.evaluate\",\"sessionId\":{sessao},\"params\":{{\"expression\":\"__som('")); b64(d, &mut t); t.push_str("')\"}}\0"); tranca(&NAV).as_mut().is_some_and(|n| n.envia.write_all(t.as_bytes()).is_ok()) });
        if let Err(e) = r { log(&format!("som: {e}")); let _ = tx.send(Err(e)); } CoUninitialize(); });
    match rx.recv_timeout(Duration::from_secs(6)) { Ok(Ok(())) => "ok".into(), Ok(Err(e)) => format!("erro {e}"), Err(_) => { cala(); "erro sem resposta".into() } }
}

// ---------- 4. Rich Presence ----------
fn quadro(f: &mut File, op: u32, t: &str) -> std::io::Result<()> { let mut b = op.to_le_bytes().to_vec(); b.extend((t.len() as u32).to_le_bytes()); b.extend(t.as_bytes()); f.write_all(&b) }
fn resposta(f: &mut File) -> std::io::Result<String> { let mut h = [0u8; 8]; f.read_exact(&mut h)?; let n = u32::from_le_bytes([h[4], h[5], h[6], h[7]]).min(1 << 20) as usize; let mut b = vec![0; n]; f.read_exact(&mut b)?; Ok(String::from_utf8_lossy(&b).into_owned()) }
fn presenca(app: String, atividade: String) {
    thread::spawn(move || { let eu = unsafe { GetCurrentProcessId() };
        for i in 0..10 { let Ok(mut f) = File::options().read(true).write(true).open(format!("\\\\.\\pipe\\discord-ipc-{i}")) else { continue }; let mut dono = 0; unsafe { GetNamedPipeServerProcessId(f.as_raw_handle(), &mut dono) }; if dono != eu { continue; }
            let r = quadro(&mut f, 0, &format!("{{\"v\":1,\"client_id\":{}}}", j(&app))).and_then(|_| resposta(&mut f)).and_then(|a| if a.contains("READY") { quadro(&mut f, 1, &format!("{{\"cmd\":\"SET_ACTIVITY\",\"nonce\":\"1\",\"args\":{{\"pid\":{eu},\"activity\":{atividade}}}}}")).and_then(|_| resposta(&mut f)) } else { Ok(a) });
            match r { Ok(a) if a.contains("\"ERROR\"") || !a.contains("SET_ACTIVITY") => log(&format!("presenca recusada: {}", a.chars().take(200).collect::<String>())), Ok(_) => { log("presenca publicada"); *tranca(&RPC) = Some(f); }, Err(e) => log(&format!("presenca: {e}")) } return; }
        log("presenca: canal do Discord nao encontrado"); });
}

// ---------- funções que o plugin chama ----------
unsafe fn texto<'a>(a: *const u8, n: usize) -> &'a str { if a.is_null() || n == 0 { "" } else { std::str::from_utf8(slice::from_raw_parts(a, n)).unwrap_or("") } }
macro_rules! exporta { ($n:ident, |$a:ident| $c:expr) => { #[no_mangle] pub unsafe extern "C" fn $n(a: *const u8, n: usize, r: Reply, s: P) { let $a = texto(a, n); let o: String = $c; r(s, o.as_ptr(), o.len()) } } }
exporta!(estado, |_a| format!("{{\"botao\":{},\"cliques\":{},\"navegador\":{}}}", ALVO.load(SeqCst) != 0, CLIQUES.load(SeqCst), tranca(&NAV).is_some()));
exporta!(janelas, |_a| { let mut v: Vec<(String, u32)> = Vec::new(); EnumWindows(cada, &mut v as *mut _ as isize); format!("[{}]", v.iter().map(|(t, p)| format!("[{},{p}]", j(t))).collect::<Vec<_>>().join(",")) });
// Pasta do navegador invisível, ao lado dos dados deste Discord. É só dele: não toca no seu Chrome nem nas suas contas.
exporta!(perfil, |_a| std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("vdoshare-navegador").to_string_lossy().into_owned())).unwrap_or_default());
// 1ª linha: pasta do perfil; demais: opções do navegador
exporta!(abrir, |a| { let (p, x) = a.split_once('\n').unwrap_or((a, "")); match abre(x, p) { Ok(n) => format!("ok {n}"), Err(e) => format!("erro {e}") } });
exporta!(enviar, |a| match tranca(&NAV).as_mut() { Some(n) => { let mut b = a.as_bytes().to_vec(); b.push(0); if n.envia.write_all(&b).is_ok() { "ok".into() } else { "erro".into() } } None => "fechado".into() });
exporta!(ler, |_a| { let v: Vec<String> = tranca(&FILA).drain(..).collect(); format!("[{}]", v.join(",")) });
// 1ª linha: modo; 2ª: sessão da página
exporta!(som_iniciar, |a| { let (m, s) = a.split_once('\n').unwrap_or((a, "")); som(m, s) });
exporta!(fechar, |_a| { encerra(); "ok".into() });
exporta!(presenca_definir, |a| { *tranca(&RPC) = None; if let Some((app, at)) = a.split_once('\n') { presenca(app.into(), at.into()); } "ok".into() });
#[cfg(teste)] exporta!(teste_localiza, |a| { let h = LoadLibraryExW(w(a).as_ptr(), ptr::null_mut(), 1) as usize; if h == 0 { format!("nao carregou {}", GetLastError()) } else { let t = std::time::Instant::now(); let r = localiza(h); format!("{:?} em {} ms", r.map(|f| format!("rva 0x{:x}", f - h)), t.elapsed().as_millis()) } });
#[cfg(teste)] exporta!(teste_clique, |_a| { let f = ALVO.load(SeqCst); if f == 0 { "sem gancho".into() } else { let g: unsafe extern "C" fn(P, P) = std::mem::transmute(f); g(ptr::null_mut(), ptr::null_mut()); "chamado".into() } });
