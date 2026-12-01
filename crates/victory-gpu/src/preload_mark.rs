//! Marcas do preparo de shaders e pipelines (`victory preload`): uma para "foi feito com
//! estas traduções" e outra para "o jogador disse não". O menu F1 pergunta, numa partida
//! aberta pelo launcher, se quer preparar quando não há nenhuma das duas para a tradução
//! de agora (`crate::shader_cache::translation`): um motor novo, ou uma opção que entra na
//! chave do cache (o ray tracing, por exemplo), pede um preparo novo.
//!
//! As marcas ficam ao lado do resto do preparo, na pasta `pipelines` do cache
//! (`VICTORY_CACHE_DIR`): limpar o cache as leva junto.

use std::path::PathBuf;

/// A pasta das marcas: a de pipelines do cache que esta partida abriu
/// (`crate::shader_cache::use_shader_cache`), se abriu um.
fn folder() -> Option<PathBuf> {
    crate::pipeline::samplers::folder()
}

/// O nome das marcas desta tradução: os 8 primeiros bytes da sua identidade, em hexa.
fn id() -> String {
    crate::shader_cache::translation()[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// As marcas desta tradução na pasta de pipelines `dir`: (preparado, recusado).
fn marks_in(dir: &std::path::Path) -> (PathBuf, PathBuf) {
    let id = id();
    (dir.join(format!("preparado-{id}.txt")), dir.join(format!("preparado-{id}.nao.txt")))
}

/// As marcas desta tradução no cache desta partida: (preparado, recusado).
pub fn marks() -> Option<(PathBuf, PathBuf)> {
    Some(marks_in(&folder()?))
}

fn write(path: &std::path::Path, text: &str) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text).is_ok()
}

/// Anota que o preparo terminou com esta tradução, na pasta de pipelines `dir` do cache
/// (chamado pelo `victory preload` ao terminar bem).
pub fn mark_preloaded(dir: &std::path::Path) -> bool {
    write(&marks_in(dir).0, "shaders e pipelines preparados com estas traduções\r\n")
}

/// Anota que o jogador não quis preparar com esta tradução (o menu não pergunta de novo).
pub fn mark_declined() -> bool {
    marks().is_some_and(|(_, declined)| write(&declined, "o jogador não quis preparar com estas traduções\r\n"))
}

/// Se ainda não houve preparo nem recusa com esta tradução.
pub fn not_asked_yet() -> bool {
    marks().is_some_and(|(done, declined)| !done.exists() && !declined.exists())
}

#[cfg(test)]
mod tests {
    #[test]
    fn as_marcas_tem_nomes_diferentes() {
        let id = super::id();
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
