//! HTTPS pelo WinHTTP do próprio Windows (o TLS e o proxy do sistema, sem crate de rede): pedidos GET inteiros ou por
//! faixa (`Range`), e o endereço final depois dos redirecionamentos (o GitHub manda as releases para outro servidor).

use std::os::raw::c_void;

use windows_sys::Win32::Networking::WinHttp::*;

const AGENT: &str = "AconteseNvidia";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Uma resposta: status, corpo e os cabeçalhos pedidos.
pub struct Reply {
    pub status: u32,
    pub body: Vec<u8>,
    pub location: Option<String>,
    pub content_range: Option<String>,
}

/// Um handle do WinHTTP, fechado ao sair.
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: um handle aberto pelo WinHTTP, fechado uma vez.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn last_error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// `https://host/caminho?query` → (host, "/caminho?query").
fn split(url: &str) -> Result<(String, String), String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| format!("só https: {url}"))?;
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_owned()), |(h, p)| (h, format!("/{p}")));
    if host.is_empty() || host.contains([' ', '@']) {
        return Err(format!("endereço inválido: {url}"));
    }
    Ok((host.to_owned(), path))
}

/// Um cabeçalho da resposta, pelo nome.
fn header(req: *mut c_void, name: &str) -> Option<String> {
    let name = wide(name);
    let mut buf = vec![0u16; 4096];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer e tamanho em bytes válidos; o nome termina em zero.
    let ok = unsafe {
        WinHttpQueryHeaders(req, WINHTTP_QUERY_CUSTOM, name.as_ptr(), buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut())
    };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..size as usize / 2]))
}

/// GET de `url` (`range`: bytes de..até, inclusive). `follow`: segue redirecionamentos sozinho. `progress` recebe os
/// bytes lidos até agora.
pub fn get(url: &str, range: Option<(u64, u64)>, follow: bool, progress: &mut dyn FnMut(u64)) -> Result<Reply, String> {
    let (host, path) = split(url)?;
    let (agent, host_w, path_w, verb) = (wide(AGENT), wide(&host), wide(&path), wide("GET"));
    // SAFETY: textos terminados em zero que vivem durante as chamadas; handles fechados pelo `Handle`.
    unsafe {
        let session =
            Handle(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err(last_error("WinHttpOpen"));
        }
        let connect = Handle(WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connect.0.is_null() {
            return Err(last_error("WinHttpConnect"));
        }
        let req = Handle(WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(last_error("WinHttpOpenRequest"));
        }
        if !follow {
            let off: u32 = WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(req.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4);
        }
        let headers = range.map(|(a, b)| wide(&format!("Range: bytes={a}-{b}\r\n")));
        let (hp, hl) = headers.as_ref().map_or((std::ptr::null(), 0), |h| (h.as_ptr(), (h.len() - 1) as u32));
        if WinHttpSendRequest(req.0, hp, hl, std::ptr::null(), 0, 0, 0) == 0 {
            return Err(last_error("WinHttpSendRequest"));
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
            return Err(last_error("WinHttpReceiveResponse"));
        }
        let mut status: u32 = 0;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&raw mut status).cast(),
            &mut size,
            std::ptr::null_mut(),
        );
        let location = header(req.0, "Location");
        let content_range = header(req.0, "Content-Range");
        let mut body = Vec::new();
        if (200..300).contains(&status) {
            let mut chunk = vec![0u8; 1 << 16];
            loop {
                let mut read = 0u32;
                if WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read) == 0 {
                    return Err(last_error("WinHttpReadData"));
                }
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                progress(body.len() as u64);
            }
        }
        Ok(Reply { status, body, location, content_range })
    }
}

/// O endereço final de `url` (seguindo até 6 redirecionamentos) e o tamanho total do arquivo, pedindo 1 byte.
pub fn resolve(url: &str) -> Result<(String, u64), String> {
    let mut at = url.to_owned();
    for _ in 0..6 {
        let r = get(&at, Some((0, 0)), false, &mut |_| {})?;
        match r.status {
            301 | 302 | 303 | 307 | 308 => {
                at = r.location.ok_or("redirecionamento sem endereço")?;
            }
            206 => {
                let total = r
                    .content_range
                    .as_deref()
                    .and_then(|c| c.rsplit('/').next())
                    .and_then(|t| t.trim().parse::<u64>().ok())
                    .ok_or("o servidor não disse o tamanho do arquivo")?;
                return Ok((at, total));
            }
            other => return Err(format!("o servidor respondeu HTTP {other} para {at}")),
        }
    }
    Err("redirecionamentos demais".to_owned())
}

/// Os bytes `de..=até` de `url` (que já é o endereço final).
pub fn range(url: &str, from: u64, to: u64, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
    let r = get(url, Some((from, to)), true, progress)?;
    if r.status != 206 {
        return Err(format!("o servidor não deu a faixa pedida (HTTP {})", r.status));
    }
    if r.body.len() as u64 != to - from + 1 {
        return Err(format!("faixa incompleta: {} de {} bytes", r.body.len(), to - from + 1));
    }
    Ok(r.body)
}
