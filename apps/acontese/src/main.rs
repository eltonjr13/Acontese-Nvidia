//! AconteseNvidia: o launcher do VIctory (fusão trustno1 + o pacote do VIctory Brasil). Instalação, configurações (as
//! mesmas do menu F1 do jogo, no mesmo arquivo), DLSS e geração de quadros oficiais da NVIDIA e o jogo. A tela é um app
//! nativo do Windows (Win32 + Direct2D, `ui`); o resto é o mesmo de sempre.
//!
//! Sem argumentos: a tela. `--play`: abre o jogo direto (o "SAVE AND RESTART" do F1 usa); com `VICTORY_PRELOAD=1`
//! e/ou `VICTORY_CLEAR_SHADERS=1` no ambiente (o preparo e a limpeza do F1), abre a tela, prepara/limpa e joga ao fim. `--nvidia-para <pasta>`:
//! baixa os arquivos da NVIDIA para a pasta e grava o resultado em `<pasta>.resultado.txt` (teste e scripts).
//! Para quem publica (`atualizar`): `--gerar-chave <pasta>` cria o par de chaves das atualizações e
//! `--assinar <pacote.zip> <chave-privada.bin>` grava `<pacote.zip>.sig`; `--conferir <pacote.zip>` confere o `.sig`
//! com a chave pública embutida. `--atualizado <versão>`: aberto depois de uma atualização (só mostra o aviso).

#![windows_subsystem = "windows"]

mod atualizar;
mod config;
mod dialog;
mod icone;
mod install;
mod launch;
mod mover;
mod net;
mod nvidia;
mod settings;
mod ui;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cfg = config::Launcher::load();
    if args.iter().any(|a| a == "--play") {
        // O F1 ("PRELOAD SHADERS" / "CLEAR SHADER CACHE") reabre o launcher com `--play` e VICTORY_PRELOAD=1 e/ou
        // VICTORY_CLEAR_SHADERS=1: a tela abre na INSTALAÇÃO, com o andamento, e o jogo abre ao terminar.
        if let Some(pedido) = ui::Pedido::do_ambiente() {
            ui::run(cfg, None, Some(pedido));
            return;
        }
        if let Err(e) = launch::play(&cfg) {
            message_box(&e);
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--nvidia-para") {
        let Some(dir) = args.get(i + 1) else { return };
        let dest = PathBuf::from(dir);
        let result = install::nvidia_download(&dest, &mut |_, _, _| {});
        let text = match &result {
            Ok(t) => format!("ok\r\n{t}\r\n"),
            Err(e) => format!("erro\r\n{e}\r\n"),
        };
        let _ = std::fs::write(dest.with_extension("resultado.txt"), text);
        std::process::exit(i32::from(result.is_err()));
    }
    if let Some(i) = args.iter().position(|a| a == "--gerar-chave") {
        let Some(pasta) = args.get(i + 1) else { return };
        match atualizar::gerar_chave(std::path::Path::new(pasta)) {
            Ok((privada, publica)) => message_box(&format!(
                "Chaves das atualizações criadas.\n\nPRIVADA (assina as Releases; guarde com cuidado, fora do repositório e com cópia, e nunca a mande para ninguém):\n{}\n\nPÚBLICA (vai no código do launcher):\n{}",
                privada.display(),
                publica.display()
            )),
            Err(e) => {
                message_box(&e);
                std::process::exit(1);
            }
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--assinar") {
        let (Some(zip), Some(chave)) = (args.get(i + 1), args.get(i + 2)) else { std::process::exit(2) };
        // Sem janela (o script de empacotar usa): o resultado é o .sig, ou o erro num .sig.erro.txt.
        match atualizar::assinar_pacote(std::path::Path::new(zip), std::path::Path::new(chave)) {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                let _ = std::fs::write(format!("{zip}.sig.erro.txt"), e);
                std::process::exit(1);
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--conferir") {
        let Some(zip) = args.get(i + 1) else { std::process::exit(2) };
        match atualizar::conferir_pacote(std::path::Path::new(zip)) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                let _ = std::fs::write(format!("{zip}.sig.erro.txt"), e);
                std::process::exit(1);
            }
        }
    }
    atualizar::limpar_restos(std::path::Path::new(&cfg.engine));
    // A primeira abertura desta pasta grava a configuração dela (com o que veio de uma versão antiga, se veio): daí em
    // diante a instalação é só dela.
    if !config::file().exists() {
        let _ = cfg.save();
    }
    let atualizado = args.iter().position(|a| a == "--atualizado").and_then(|i| args.get(i + 1)).cloned();
    ui::run(cfg, atualizado, None);
}

pub(crate) fn message_box(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("AconteseNvidia"));
    // SAFETY: textos terminados em zero que vivem durante a chamada.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING) };
}
