//! As telas, desenhadas a cada quadro (modo imediato): cada botão desenhado vira um alvo para o mouse, o teclado e o
//! controle. Layout como o dos launchers de recomp: a capa do jogo ocupando a janela, o principal embaixo à direita e
//! as abas no rodapé.

use crate::atualizar;
use crate::config::Launcher;
use crate::settings::{self, GROUPS, Item};

use super::gfx::{Alinha, Cor, Estilo, Gfx, Ret};
use super::{Acao, Alvo, Atualizacao, Brasa, Campo, Foto, LogView, Pagina, Tarefa};

pub const TOPO: f32 = 46.0;
pub const RODAPE: f32 = 58.0;

/// Os botões de uma linha da INSTALAÇÃO, da esquerda para a direita: rótulo, largura e ação.
type Botoes = Vec<(&'static str, f32, Option<Acao>)>;
/// Um passo da INSTALAÇÃO: número, nome, (pronto, situação) e os botões.
type Passo<'a> = (&'a str, &'a str, &'a (bool, String), Botoes);
/// Uma pasta da coluna PASTAS: nome, caminho, escolher, abrir e o rótulo do abrir.
type Pasta<'a> = (&'a str, String, Option<Acao>, Option<Acao>, &'a str);

pub const FUNDO: Cor = Cor::hex(0x0b0614);
const PAINEL: Cor = Cor(0.045, 0.024, 0.085, 0.86);
const LINHA: Cor = Cor(1.0, 1.0, 1.0, 0.10);
const TEXTO: Cor = Cor::hex(0xf7eef9);
const APAGADO: Cor = Cor::hex(0xbaa8ca);
const FRACO: Cor = Cor::hex(0x84719a);
const ROSA: Cor = Cor::hex(0xff3f8e);
const LARANJA: Cor = Cor::hex(0xff9a3c);
const OURO: Cor = Cor::hex(0xffc76a);
const CIANO: Cor = Cor::hex(0x52e3ff);
const OK: Cor = Cor::hex(0x5fe3a1);
const ERRO: Cor = Cor::hex(0xff5c6c);
const BRANCO: Cor = Cor::hex(0xffffff);
const SOL: &[(f32, Cor)] = &[(0.0, ROSA), (1.0, LARANJA)];
const LOGO: &[(f32, Cor)] = &[(0.0, BRANCO), (0.6, Cor::hex(0xffe2ef)), (1.0, Cor::hex(0xff9cc6))];

/// As abas do rodapé, na ordem.
pub const ABAS: &[(Pagina, &str)] = &[
    (Pagina::Inicio, "INÍCIO"),
    (Pagina::Graficos, "GRÁFICOS"),
    (Pagina::Desempenho, "DESEMPENHO"),
    (Pagina::Tela, "TELA"),
    (Pagina::Instalacao, "INSTALAÇÃO"),
    (Pagina::Atualizacoes, "ATUALIZAÇÕES"),
    (Pagina::Log, "LOG"),
];

/// O que as telas mostram.
pub struct Dados<'a> {
    pub foto: &'a Foto,
    pub cfg: &'a Launcher,
    pub tarefa: Option<&'a Tarefa>,
    pub atualizacao: &'a Atualizacao,
    pub pagina: Pagina,
    pub t: f32,
    pub log: &'a LogView,
    pub versao: &'static str,
}

/// Desenha e registra os alvos do quadro.
pub struct Pintor<'a> {
    pub g: &'a Gfx,
    pub alvos: &'a mut Vec<Alvo>,
    pub mouse: Option<(f32, f32)>,
    pub foco: usize,
    pub teclado: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Principal,
    Normal,
    /// Uma pílula laranja: a versão nova.
    Destaque,
    Janela,
    Fechar,
    Seta,
}

impl Pintor<'_> {
    /// Registra um alvo; volta se o mouse está em cima e se ele tem o foco do teclado.
    pub fn alvo(&mut self, r: Ret, acao: Acao, focavel: bool) -> (bool, bool) {
        let n = self.alvos.iter().filter(|a| a.focavel).count();
        let foco = focavel && self.teclado && n == self.foco;
        let sobre = self.mouse.is_some_and(|(x, y)| r.contem(x, y));
        self.alvos.push(Alvo { r, acao, focavel });
        (sobre, foco)
    }

    /// Um botão; sem `acao`, desligado.
    pub fn botao(&mut self, r: Ret, texto: &str, tipo: Tipo, acao: Option<Acao>) {
        let g = self.g;
        let ativo = acao.is_some();
        let focavel = matches!(tipo, Tipo::Principal | Tipo::Normal | Tipo::Destaque);
        let (sobre, foco) = match acao {
            Some(a) => self.alvo(r, a, focavel),
            None => (false, false),
        };
        let quente = sobre || foco;
        match tipo {
            Tipo::Principal => {
                let linha = Ret::new(r.x, r.y + (r.h - 30.0) / 2.0, r.w, 32.0);
                if ativo {
                    if quente {
                        g.brilho("jogar-luz", ROSA, r.x + r.w / 2.0, r.y + r.h / 2.0, r.w * 0.8, 0.40);
                    }
                    g.degrade("jogar", SOL, r, 7.0, (r.x, r.y), (r.direita(), r.baixo()));
                    if quente {
                        g.arredondado(r, 7.0, BRANCO.a(0.13));
                    }
                    g.texto(texto, Estilo::Grande, linha, Alinha::Centro, BRANCO);
                } else {
                    g.arredondado(r, 7.0, FUNDO.a(0.55));
                    g.contorno(r, 7.0, LINHA, 1.0);
                    g.texto(texto, Estilo::Grande, linha, Alinha::Centro, FRACO);
                }
            }
            Tipo::Normal => {
                g.arredondado(r, 5.0, if quente { BRANCO.a(0.10) } else { FUNDO.a(0.35) });
                let borda = if !ativo {
                    LINHA
                } else if quente {
                    TEXTO.a(0.75)
                } else {
                    TEXTO.a(0.30)
                };
                g.contorno(r, 5.0, borda, 1.0);
                let linha = Ret::new(r.x + 4.0, r.y + (r.h - 16.0) / 2.0, r.w - 8.0, 18.0);
                g.texto(texto, Estilo::Botao, linha, Alinha::Centro, if ativo { TEXTO } else { FRACO });
            }
            Tipo::Destaque => {
                let raio = r.h / 2.0;
                g.arredondado(r, raio, if quente { LARANJA.a(0.24) } else { FUNDO.a(0.74) });
                g.contorno(r, raio, if !ativo { LINHA } else if quente { OURO } else { LARANJA.a(0.9) }, 1.5);
                let linha = Ret::new(r.x + 8.0, r.y + (r.h - 16.0) / 2.0, r.w - 16.0, 18.0);
                g.texto(texto, Estilo::Botao, linha, Alinha::Centro, if ativo { OURO } else { FRACO });
            }
            Tipo::Janela | Tipo::Fechar => {
                if sobre {
                    g.retangulo(r, if tipo == Tipo::Fechar { ERRO.a(0.85) } else { BRANCO.a(0.10) });
                }
                g.texto(texto, Estilo::Corpo, Ret::new(r.x, r.y + (r.h - 19.0) / 2.0, r.w, 20.0), Alinha::Centro, TEXTO);
            }
            Tipo::Seta => {
                if sobre {
                    g.arredondado(r, 4.0, BRANCO.a(0.12));
                }
                let cor = if sobre { TEXTO } else { APAGADO };
                g.texto(texto, Estilo::Corpo, Ret::new(r.x, r.y + (r.h - 19.0) / 2.0, r.w, 20.0), Alinha::Centro, cor);
            }
        }
        if foco {
            g.contorno(r.expandir(3.0), 9.0, CIANO, 2.0);
        }
    }
}

/// Um painel escuro com borda, atrás do conteúdo das páginas.
fn caixa(g: &Gfx, r: Ret) {
    g.arredondado(r, 10.0, PAINEL);
    g.contorno(r, 10.0, LINHA, 1.0);
}

/// Uma etiqueta "✓ texto" que termina em `x_dir`; volta a largura.
fn etiqueta(g: &Gfx, x_dir: f32, y: f32, ok: bool, texto: &str) -> f32 {
    let rotulo = format!("{}  {texto}", if ok { "✓" } else { "✕" });
    let (w, _) = g.medir(&rotulo, Estilo::Pequeno);
    let r = Ret::new(x_dir - w - 24.0, y, w + 24.0, 27.0);
    g.arredondado(r, 13.5, FUNDO.a(0.66));
    g.contorno(r, 13.5, if ok { OK.a(0.55) } else { ERRO.a(0.7) }, 1.0);
    let cor = if ok { TEXTO } else { Cor::hex(0xffc9cf) };
    g.texto(&rotulo, Estilo::Pequeno, Ret::new(r.x + 12.0, r.y + 5.0, w + 6.0, 18.0), Alinha::Esq, cor);
    r.w
}

/// A capa (ou a arte de reserva) e o escurecido de cada página.
pub fn fundo(g: &Gfx, d: &Dados, w: f32, h: f32) {
    let tela = Ret::new(0.0, 0.0, w, h);
    if !g.capa(tela, 1.0) {
        arte(g, w, h);
    }
    if d.pagina != Pagina::Inicio {
        g.retangulo(tela, FUNDO.a(0.55));
    }
    let topo = [(0.0, FUNDO.a(0.80)), (1.0, FUNDO.a(0.0))];
    g.degrade("topo", &topo, Ret::new(0.0, 0.0, w, 110.0), 0.0, (0.0, 0.0), (0.0, 110.0));
}

/// A arte de reserva, quando não há capa: pôr do sol de Leonida desenhado aqui (céu, sol com faixas e mar).
fn arte(g: &Gfx, w: f32, h: f32) {
    let horizonte = h * 0.70;
    let ceu = [(0.0, Cor::hex(0x1a0b3d)), (0.55, Cor::hex(0xb8306f)), (0.82, Cor::hex(0xff8f5a)), (1.0, Cor::hex(0xffc477))];
    g.degrade("ceu", &ceu, Ret::new(0.0, 0.0, w, horizonte), 0.0, (0.0, 0.0), (0.0, horizonte));
    let (cx, cy, r) = (w * 0.5, horizonte - h * 0.06, h * 0.26);
    g.brilho("sol-luz", Cor::hex(0xff7aa8), cx, cy, r * 1.9, 0.5);
    g.recortar(Ret::new(0.0, 0.0, w, horizonte));
    let disco = [(0.0, Cor::hex(0xffe27a)), (0.55, Cor::hex(0xff8a5c)), (1.0, Cor::hex(0xff3f8e))];
    g.degrade("sol", &disco, Ret::new(cx - r, cy - r, 2.0 * r, 2.0 * r), r, (cx, cy - r), (cx, cy + r));
    for i in 0..6 {
        let f = i as f32;
        let y = cy + r * 0.08 + f * r * 0.16;
        g.retangulo(Ret::new(cx - r, y, 2.0 * r, 2.0 + f * 2.4), Cor::hex(0xff9a62));
    }
    g.soltar();
    let mar = [(0.0, Cor::hex(0x3a1550)), (1.0, FUNDO)];
    g.degrade("mar", &mar, Ret::new(0.0, horizonte, w, h - horizonte), 0.0, (0.0, horizonte), (0.0, h));
    for i in 0..7 {
        let f = i as f32;
        let largura = r * (1.6 - f * 0.18);
        let y = horizonte + 8.0 + f * f * 4.0;
        g.arredondado(Ret::new(cx - largura / 2.0, y, largura, 2.0), 1.0, LARANJA.a(0.5 - f * 0.06));
    }
}

/// As brasas subindo.
pub fn brasas(g: &Gfx, lista: &[Brasa]) {
    for b in lista {
        let vida = (b.vida / b.max).clamp(0.0, 1.0);
        let alfa = (vida * std::f32::consts::PI).sin() * 0.9;
        let (nome, cor) = match b.cor {
            0 => ("brasa-0", LARANJA),
            1 => ("brasa-1", ROSA),
            _ => ("brasa-2", OURO),
        };
        g.brilho(nome, cor, b.x, b.y, b.raio * 4.5, alfa * 0.45);
        g.circulo(b.x, b.y, b.raio * 0.55, cor.a(alfa));
    }
}

/// A barra de cima: a marca e os botões da janela (o resto da barra arrasta a janela).
pub fn topo(p: &mut Pintor, w: f32) {
    let g = p.g;
    let marca = Ret::new(16.0, 11.0, 28.0, 24.0);
    g.degrade("marca", SOL, marca, 5.0, (marca.x, marca.y), (marca.direita(), marca.baixo()));
    g.texto("AN", Estilo::Botao, Ret::new(marca.x, marca.y + 4.0, marca.w, 16.0), Alinha::Centro, BRANCO);
    g.texto("ACONTESE NVIDIA", Estilo::Aba, Ret::new(54.0, 15.0, 300.0, 18.0), Alinha::Esq, TEXTO.a(0.92));
    p.botao(Ret::new(w - 92.0, 0.0, 46.0, 34.0), "—", Tipo::Janela, Some(Acao::Minimizar));
    p.botao(Ret::new(w - 46.0, 0.0, 46.0, 34.0), "✕", Tipo::Fechar, Some(Acao::Fechar));
}

/// O rodapé com as abas.
pub fn abas(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let barra = Ret::new(0.0, h - RODAPE, w, RODAPE);
    g.retangulo(barra, FUNDO.a(0.90));
    g.linha(0.0, barra.y + 0.5, w, barra.y + 0.5, LINHA, 1.0);
    let mut x = 22.0;
    for (pagina, nome) in ABAS {
        let (tw, _) = g.medir(nome, Estilo::Aba);
        let r = Ret::new(x, barra.y, tw + 34.0, RODAPE);
        let (sobre, _) = p.alvo(r, Acao::Aba(*pagina), false);
        let ativa = d.pagina == *pagina;
        let cor = if ativa {
            TEXTO
        } else if sobre {
            TEXTO.a(0.85)
        } else {
            APAGADO
        };
        g.texto(nome, Estilo::Aba, Ret::new(r.x, barra.y + 20.0, r.w, 18.0), Alinha::Centro, cor);
        if ativa {
            let traco = Ret::new(r.x + 12.0, barra.baixo() - 11.0, r.w - 24.0, 2.5);
            g.degrade("aba", SOL, traco, 1.2, (traco.x, 0.0), (traco.direita(), 0.0));
        }
        x += r.w;
    }
    let versao = format!("v{} · Windows 11", d.versao);
    g.texto(&versao, Estilo::Pequeno, Ret::new(w - 250.0, barra.y + 21.0, 226.0, 16.0), Alinha::Dir, FRACO);
}

/// Um aviso no pé da tela, acima das abas.
pub fn aviso(g: &Gfx, w: f32, h: f32, ok: bool, texto: &str, alfa: f32) {
    let largura = (w - 120.0).min(720.0);
    let altura = g.altura_paragrafo(texto, Estilo::Corpo, largura - 40.0) + 26.0;
    let r = Ret::new((w - largura) / 2.0, h - RODAPE - altura - 18.0, largura, altura);
    g.arredondado(r, 8.0, FUNDO.a(0.94 * alfa));
    g.contorno(r, 8.0, LINHA.a(0.10 * alfa), 1.0);
    g.retangulo(Ret::new(r.x, r.y + 8.0, 3.0, r.h - 16.0), (if ok { OK } else { ERRO }).a(alfa));
    g.paragrafo(texto, Estilo::Corpo, Ret::new(r.x + 22.0, r.y + 13.0, largura - 40.0, altura), TEXTO.a(alfa));
}

/// INÍCIO: a capa à vista, e embaixo à direita a marca, o botão principal e as etiquetas.
pub fn inicio(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let base = h - RODAPE;
    // Escurece embaixo e à direita, onde fica o texto; o centro da capa (o logo do jogo) fica à vista.
    let chao = [(0.0, FUNDO.a(0.0)), (1.0, FUNDO.a(0.93))];
    g.degrade("chao", &chao, Ret::new(0.0, h * 0.45, w, base - h * 0.45), 0.0, (0.0, h * 0.45), (0.0, base));
    let lado = [(0.0, FUNDO.a(0.0)), (1.0, FUNDO.a(0.86))];
    g.degrade("lado", &lado, Ret::new(w * 0.52, TOPO, w * 0.48, base - TOPO), 0.0, (w * 0.52, 0.0), (w, 0.0));

    let f = d.foto;
    let dir = w - 52.0;
    let largura = (w * 0.62).min(760.0);
    let x = dir - largura;
    let mut y = base - 352.0;
    // Sombra atrás da marca: legível sobre qualquer parte da capa.
    g.texto("ACONTESE", Estilo::Logo, Ret::new(x + 2.0, y + 3.0, largura, 72.0), Alinha::Dir, FUNDO.a(0.55));
    g.texto_degrade("ACONTESE", Estilo::Logo, Ret::new(x, y, largura, 72.0), Alinha::Dir, "logo", LOGO);
    y += 70.0;
    g.texto("NVIDIA · VICTORY BRASIL", Estilo::LogoSub, Ret::new(x + 1.0, y + 2.0, largura, 22.0), Alinha::Dir, FUNDO.a(0.6));
    g.texto("NVIDIA · VICTORY BRASIL", Estilo::LogoSub, Ret::new(x, y, largura, 22.0), Alinha::Dir, CIANO);
    y += 42.0;

    let preparando = d.tarefa.is_some_and(|t| t.nome == "preload");
    let baixando_motor = d.tarefa.filter(|t| t.nome == "motor");
    let (rotulo, acao) = if let Some(t) = baixando_motor {
        (format!("BAIXANDO O MOTOR… {}%", (t.fracao.unwrap_or(0.0) * 100.0) as i32), None)
    } else if !f.motor.0 {
        // Sem o motor (só o launcher extraído, ou a pasta engine perdida): baixa da Release, conferido.
        ("BAIXAR O MOTOR".to_owned(), d.tarefa.is_none().then_some(Acao::BaixarMotor))
    } else if !f.jogo.0 {
        ("ESCOLHER O JOGO".to_owned(), Some(Acao::EscolherJogo))
    } else if preparando {
        ("PREPARANDO…".to_owned(), None)
    } else if f.rodando {
        ("JOGO ABERTO".to_owned(), None)
    } else {
        ("JOGAR".to_owned(), Some(Acao::Jogar))
    };
    let largura_botao = if rotulo.chars().count() > 18 {
        420.0
    } else if rotulo.chars().count() > 8 {
        330.0
    } else {
        270.0
    };
    p.botao(Ret::new(dir - largura_botao, y, largura_botao, 66.0), &rotulo, Tipo::Principal, acao);
    y += 86.0;

    // Etiquetas da direita para a esquerda, quebrando a linha quando não cabem.
    let mut etiquetas: Vec<(bool, String)> = Vec::new();
    etiquetas.push((f.jogo.0, f.jogo_nome.clone().unwrap_or_else(|| if f.jogo.0 { "Jogo".to_owned() } else { "Jogo não encontrado".to_owned() })));
    etiquetas.push((f.motor.0, if f.motor.0 { "Motor VIctory".to_owned() } else { "Sem o motor".to_owned() }));
    etiquetas.push((f.nvidia.0, if f.nvidia.0 { "DLSS oficial da NVIDIA".to_owned() } else { "Sem os arquivos da NVIDIA".to_owned() }));
    etiquetas.push((f.cache.0, if f.cache.0 { f.cache.1.clone() } else { "Shaders não preparados".to_owned() }));
    if let Some(placa) = &f.placa {
        etiquetas.push((true, placa.clone()));
    }
    let limite = dir - largura - 120.0;
    let mut cx = dir;
    for (ok, texto) in etiquetas.iter().rev() {
        let (tw, _) = g.medir(&format!("✓  {texto}"), Estilo::Pequeno);
        if cx - tw - 24.0 < limite {
            cx = dir;
            y += 34.0;
        }
        cx -= etiqueta(g, cx, y, *ok, texto) + 8.0;
    }
    y += 42.0;
    if !f.resumo.is_empty() {
        g.texto(&f.resumo, Estilo::Pequeno, Ret::new(x - 120.0, y, largura + 120.0, 18.0), Alinha::Dir, APAGADO);
        y += 20.0;
    }
    if !f.notas.is_empty() {
        g.texto(&f.notas.join(" · "), Estilo::Pequeno, Ret::new(x - 120.0, y, largura + 120.0, 18.0), Alinha::Dir, OURO);
        y += 20.0;
    }
    let dica = if f.jogo.0 {
        "No jogo: F1 abre as configurações · F3 mostra os números"
    } else {
        "Aponte a pasta da sua cópia do jogo (a que tem game_scarlett_master.exe)"
    };
    g.texto(dica, Estilo::Pequeno, Ret::new(x - 120.0, y, largura + 120.0, 18.0), Alinha::Dir, FRACO);

    // Versão nova: uma pílula no alto (desenhada depois do JOGAR, que continua o primeiro do teclado).
    if let Some(v) = &d.atualizacao.nova {
        let atualizando = d.tarefa.is_some_and(|t| t.nome == "atualizar");
        let (texto, acao) = if atualizando {
            ("ATUALIZANDO…".to_owned(), None)
        } else if atualizar::configurada() {
            (format!("NOVA VERSÃO {} · ATUALIZAR", v.tag), d.tarefa.is_none().then_some(Acao::Atualizar))
        } else {
            (format!("NOVA VERSÃO {} · BAIXAR", v.tag), Some(Acao::Abrir(atualizar::pagina_das_releases())))
        };
        let (tw, _) = g.medir(&texto, Estilo::Botao);
        let r = Ret::new(dir - tw - 44.0, TOPO + 12.0, tw + 44.0, 34.0);
        p.botao(r, &texto, Tipo::Destaque, acao);
    }
}

fn grupo(nome: &str) -> &'static [Item] {
    GROUPS.iter().find(|g| g.name == nome).map_or(&[], |g| g.items)
}

/// GRÁFICOS, DESEMPENHO e TELA: as opções do F1, em duas colunas.
pub fn opcoes(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let (titulo, sub, colunas): (&str, &str, Vec<(&str, &'static [Item])>) = match d.pagina {
        Pagina::Graficos => (
            "GRÁFICOS",
            "DLSS, geração de quadros, perfil do console e luz. Valem no próximo início; o F1 do jogo mostra e grava as mesmas.",
            vec![("IMAGEM", grupo("IMAGEM")), ("LUZ E EFEITOS", grupo("LUZ E EFEITOS"))],
        ),
        Pagina::Desempenho => {
            let motor = grupo("MOTOR");
            let meio = motor.len().div_ceil(2);
            (
                "DESEMPENHO",
                "Chaves do motor, com o pacote da thread de envio do VIctory Brasil. Na dúvida, deixe como está.",
                vec![("MOTOR", &motor[..meio]), ("", &motor[meio..])],
            )
        }
        _ => ("TELA", "Janela, números na tela, mouse e teclado.", vec![("TELA", grupo("TELA"))]),
    };
    let painel = Ret::new(32.0, TOPO + 10.0, w - 64.0, h - TOPO - RODAPE - 22.0);
    caixa(g, painel);
    g.texto(titulo, Estilo::Titulo, Ret::new(painel.x + 28.0, painel.y + 18.0, 500.0, 40.0), Alinha::Esq, TEXTO);
    g.texto(sub, Estilo::Pequeno, Ret::new(painel.x + 30.0, painel.y + 60.0, painel.w - 290.0, 18.0), Alinha::Esq, APAGADO);
    let topo = painel.y + 96.0;
    let n = colunas.len() as f32;
    let largura = (painel.w - 56.0 - (n - 1.0) * 28.0) / n;
    for (i, (nome, itens)) in colunas.iter().enumerate() {
        let x = painel.x + 28.0 + i as f32 * (largura + 28.0);
        let mut y = topo;
        if !nome.is_empty() {
            g.texto(nome, Estilo::Aba, Ret::new(x + 14.0, y, largura, 18.0), Alinha::Esq, CIANO);
        }
        y += 26.0;
        for item in *itens {
            linha_opcao(p, Ret::new(x, y, largura, 52.0), item, &d.foto.linhas);
            y += 56.0;
        }
    }
    p.botao(Ret::new(painel.direita() - 222.0, painel.y + 24.0, 196.0, 36.0), "RESTAURAR PADRÕES", Tipo::Normal, Some(Acao::Restaurar));
}

fn linha_opcao(p: &mut Pintor, r: Ret, item: &'static Item, linhas: &[(String, String)]) {
    let g = p.g;
    let atual = settings::saved(linhas, item.var).unwrap_or(item.values[0].0);
    let nome = item.values.iter().find(|(v, _)| *v == atual).map_or(atual, |(_, n)| *n);
    let (sobre, foco) = p.alvo(r, Acao::Opcao { var: item.var, passo: 1 }, true);
    if sobre || foco {
        g.arredondado(r, 6.0, BRANCO.a(0.05));
    }
    if foco {
        g.retangulo(Ret::new(r.x, r.y + 9.0, 3.0, r.h - 18.0), CIANO);
    }
    let texto = r.w - 262.0;
    let y_rotulo = if item.help.is_empty() { r.y + 17.0 } else { r.y + 8.0 };
    // Rótulo longo: a mesma letra, um pouco mais estreita, em vez de cortar.
    let estilo = if g.medir(item.label, Estilo::Forte).0 > texto { Estilo::FortePequeno } else { Estilo::Forte };
    g.texto(item.label, estilo, Ret::new(r.x + 14.0, y_rotulo, texto, 18.0), Alinha::Esq, TEXTO);
    if !item.help.is_empty() {
        g.texto(item.help, Estilo::Pequeno, Ret::new(r.x + 14.0, r.y + 28.0, texto, 16.0), Alinha::Esq, FRACO);
    }
    let seletor = Ret::new(r.direita() - 232.0, r.y + (r.h - 32.0) / 2.0, 222.0, 32.0);
    g.arredondado(seletor, 5.0, FUNDO.a(0.55));
    g.contorno(seletor, 5.0, if foco { CIANO.a(0.7) } else { LINHA }, 1.0);
    g.texto(nome, Estilo::Botao, Ret::new(seletor.x + 32.0, seletor.y + 8.0, seletor.w - 64.0, 18.0), Alinha::Centro, TEXTO);
    p.botao(Ret::new(seletor.x + 2.0, seletor.y + 2.0, 28.0, 28.0), "◀", Tipo::Seta, Some(Acao::Opcao { var: item.var, passo: -1 }));
    p.botao(Ret::new(seletor.direita() - 30.0, seletor.y + 2.0, 28.0, 28.0), "▶", Tipo::Seta, Some(Acao::Opcao { var: item.var, passo: 1 }));
}

/// O andamento de uma tarefa: título, porcentagem, barra, texto, tempo e a dica.
fn bloco_tarefa(g: &Gfx, r: Ret, t: &Tarefa, agora: f32) {
    g.texto(&t.titulo, Estilo::Forte, Ret::new(r.x, r.y, r.w - 90.0, 18.0), Alinha::Esq, OURO);
    if let Some(f) = t.fracao {
        let pct = format!("{}%", (f * 100.0).floor() as i32);
        g.texto(&pct, Estilo::Porcento, Ret::new(r.direita() - 90.0, r.y - 6.0, 90.0, 28.0), Alinha::Dir, OURO);
    }
    let barra = Ret::new(r.x, r.y + 28.0, r.w, 8.0);
    g.arredondado(barra, 4.0, BRANCO.a(0.08));
    match t.fracao {
        Some(f) => {
            let cheio = Ret::new(barra.x, barra.y, (barra.w * f.clamp(0.0, 1.0)).max(8.0), barra.h);
            g.degrade("barra", SOL, cheio, 4.0, (barra.x, 0.0), (barra.direita(), 0.0));
        }
        None => {
            // Sem total conhecido: um pedaço que corre sem fim.
            let pos = (agora * 0.55).fract() * 1.35 - 0.35;
            let pedaco = Ret::new(barra.x + pos * barra.w, barra.y, barra.w * 0.32, barra.h);
            g.recortar(barra);
            g.degrade("barra", SOL, pedaco, 4.0, (pedaco.x, 0.0), (pedaco.direita(), 0.0));
            g.soltar();
        }
    }
    g.texto(&t.texto, Estilo::Pequeno, Ret::new(r.x, r.y + 46.0, r.w, 18.0), Alinha::Esq, TEXTO);
    let mut tempo = format!("{} decorridos", duracao(t.segundos));
    if let Some(s) = t.resta {
        tempo.push_str(&if s < 60 { " · falta menos de 1 min".to_owned() } else { format!(" · faltam ~{} min", (s + 30) / 60) });
    }
    g.texto(&tempo, Estilo::Mono, Ret::new(r.x, r.y + 66.0, r.w, 18.0), Alinha::Esq, FRACO);
    if t.nome == "preload" {
        let dica = "Pode deixar rodando: a primeira vez é a mais demorada. Se fechar o launcher, o preparo para; o que ficou pronto fica guardado e o próximo continua dali.";
        g.paragrafo(dica, Estilo::Pequeno, Ret::new(r.x, r.y + 88.0, r.w, 40.0), FRACO);
    }
}

/// 845 s → "14 min 05 s".
pub fn duracao(s: u64) -> String {
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, s / 60 % 60),
    }
}

/// INSTALAÇÃO: os quatro passos e as pastas.
pub fn instalacao(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let painel = Ret::new(32.0, TOPO + 10.0, w - 64.0, h - TOPO - RODAPE - 22.0);
    caixa(g, painel);
    let esquerda = Ret::new(painel.x + 28.0, painel.y + 18.0, (painel.w - 84.0) * 0.57, painel.h - 36.0);
    g.texto("INSTALAÇÃO", Estilo::Titulo, Ret::new(esquerda.x, esquerda.y, 400.0, 40.0), Alinha::Esq, TEXTO);
    let sub = "Aponte para a sua cópia do jogo. Nada do jogo é distribuído pelo AconteseNvidia.";
    g.texto(sub, Estilo::Pequeno, Ret::new(esquerda.x + 2.0, esquerda.y + 42.0, esquerda.w, 18.0), Alinha::Esq, APAGADO);

    let f = d.foto;
    let livre = d.tarefa.is_none();
    let pode_preparar = livre && f.jogo.0 && f.motor.0;
    let atalho = (
        f.atalho,
        if f.atalho {
            "na área de trabalho e no Menu Iniciar".to_owned()
        } else if f.icone.is_some() {
            "área de trabalho e Menu Iniciar, com o VI do seu jogo".to_owned()
        } else {
            "área de trabalho e Menu Iniciar".to_owned()
        },
    );
    // Os botões de cada passo, da esquerda para a direita (rótulo, largura, ação). Sem o motor: escolher a pasta dele
    // ou baixar.
    let motor: Botoes = if f.motor.0 {
        vec![("ESCOLHER PASTA", 206.0, Some(Acao::EscolherMotor))]
    } else {
        vec![("ESCOLHER", 98.0, Some(Acao::EscolherMotor)), ("BAIXAR O MOTOR", 160.0, livre.then_some(Acao::BaixarMotor))]
    };
    let passos: [Passo; 5] = [
        ("I", "JOGO", &f.jogo, vec![("ESCOLHER PASTA", 206.0, Some(Acao::EscolherJogo))]),
        ("II", "MOTOR", &f.motor, motor),
        (
            "III",
            "DLSS E GERAÇÃO DE QUADROS",
            &f.nvidia,
            vec![(if f.nvidia.0 { "BAIXAR DE NOVO" } else { "BAIXAR DA NVIDIA" }, 206.0, livre.then_some(Acao::BaixarNvidia))],
        ),
        (
            "IV",
            "SHADERS",
            &f.cache,
            vec![(if f.cache.0 { "PREPARAR DE NOVO" } else { "PREPARAR SHADERS" }, 206.0, pode_preparar.then_some(Acao::Preparar))],
        ),
        ("V", "ATALHOS", &atalho, vec![(if f.atalho { "REFAZER ATALHOS" } else { "CRIAR ATALHOS" }, 206.0, Some(Acao::CriarAtalhos))]),
    ];
    let mut y = esquerda.y + 78.0;
    for (num, nome, (ok, msg), botoes) in passos {
        let linha = Ret::new(esquerda.x, y, esquerda.w, 62.0);
        let ocupado: f32 = botoes.iter().map(|(_, l, _)| l + 8.0).sum();
        let texto_w = linha.w - 84.0 - ocupado;
        g.texto(num, Estilo::Forte, Ret::new(linha.x, y + 13.0, 34.0, 20.0), Alinha::Esq, ROSA);
        let marca = if *ok { "✓" } else { "✕" };
        g.texto(marca, Estilo::Forte, Ret::new(linha.x + 38.0, y + 12.0, 20.0, 20.0), Alinha::Esq, if *ok { OK } else { ERRO });
        g.texto(nome, Estilo::Forte, Ret::new(linha.x + 60.0, y + 12.0, texto_w, 20.0), Alinha::Esq, TEXTO);
        g.texto(msg, Estilo::Pequeno, Ret::new(linha.x + 60.0, y + 33.0, texto_w, 18.0), Alinha::Esq, APAGADO);
        let mut bx = linha.direita() - ocupado + 8.0;
        for (rotulo, largura, acao) in botoes {
            p.botao(Ret::new(bx, y + 13.0, largura, 36.0), rotulo, Tipo::Normal, acao);
            bx += largura + 8.0;
        }
        g.linha(linha.x, linha.baixo() + 4.0, linha.direita(), linha.baixo() + 4.0, LINHA, 1.0);
        y += 70.0;
    }
    if let Some(t) = d.tarefa {
        bloco_tarefa(g, Ret::new(esquerda.x, y + 14.0, esquerda.w, 140.0), t, d.t);
    }

    // As pastas, à direita.
    let x = esquerda.direita() + 28.0;
    let direita = Ret::new(x, painel.y + 26.0, painel.direita() - 28.0 - x, painel.h - 52.0);
    g.linha(x - 14.0, painel.y + 24.0, x - 14.0, painel.baixo() - 24.0, LINHA, 1.0);
    g.texto("PASTAS", Estilo::Aba, Ret::new(direita.x, direita.y, 200.0, 18.0), Alinha::Esq, CIANO);
    let c = d.cfg;
    let capa = if c.capa.is_empty() { "a arte do seu jogo (xbs_splash.png)".to_owned() } else { c.capa.clone() };
    let pai = |s: &str| std::path::Path::new(s).parent().map_or(String::new(), |p| p.to_string_lossy().into_owned());
    let pastas: [Pasta; 5] = [
        ("DADOS (SAVES E LOGS)", c.data_dir.clone(), Some(Acao::EscolherPasta(Campo::Dados)), Some(Acao::Abrir(c.data_dir.clone())), "ABRIR"),
        ("CACHE DE SHADERS", c.cache_dir.clone(), Some(Acao::EscolherPasta(Campo::Cache)), Some(Acao::Abrir(c.cache_dir.clone())), "ABRIR"),
        ("ARQUIVOS DA NVIDIA", c.nvidia_dir.clone(), Some(Acao::EscolherPasta(Campo::Nvidia)), Some(Acao::Abrir(c.nvidia_dir.clone())), "ABRIR"),
        (
            "CONFIGURAÇÕES (AS DO F1)",
            c.menu_file.clone(),
            Some(Acao::EscolherPasta(Campo::Config)),
            Some(Acao::Abrir(pai(&c.menu_file))),
            "ABRIR",
        ),
        ("CAPA", capa, Some(Acao::EscolherCapa), (!c.capa.is_empty()).then_some(Acao::CapaDoJogo), "DO JOGO"),
    ];
    // Cada pasta ocupa 70 px; o espaço entre elas encolhe na janela baixa para caber o botão de baixo.
    let passo = ((direita.h - 30.0 - 110.0) / 5.0).clamp(74.0, 86.0);
    let mut y = direita.y + 30.0;
    for (rotulo, caminho, escolher, abrir, nome_abrir) in pastas {
        g.texto(rotulo, Estilo::Botao, Ret::new(direita.x, y, direita.w, 16.0), Alinha::Esq, TEXTO);
        g.texto(&caminho, Estilo::Pequeno, Ret::new(direita.x, y + 19.0, direita.w, 16.0), Alinha::Esq, FRACO);
        let mut bx = direita.x;
        if escolher.is_some() {
            p.botao(Ret::new(bx, y + 42.0, 104.0, 28.0), "ESCOLHER", Tipo::Normal, escolher);
            bx += 112.0;
        }
        p.botao(Ret::new(bx, y + 42.0, 104.0, 28.0), nome_abrir, Tipo::Normal, abrir);
        y += passo;
    }
    let baixo = painel.baixo() - 26.0;
    p.botao(Ret::new(direita.x, baixo - 58.0, 340.0, 28.0), "TRAZER TUDO PARA A PASTA DO LAUNCHER", Tipo::Normal, Some(Acao::PastasDoLauncher));
    let arquivo = format!("Configuração desta instalação: {}", crate::config::file().display());
    g.texto(&arquivo, Estilo::Pequeno, Ret::new(direita.x, baixo - 18.0, direita.w, 16.0), Alinha::Esq, FRACO);
}

/// ATUALIZAÇÕES: a versão instalada, a procura nas Releases do GitHub, o botão de atualizar e o que mudou.
pub fn atualizacoes(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let painel = Ret::new(32.0, TOPO + 10.0, w - 64.0, h - TOPO - RODAPE - 22.0);
    caixa(g, painel);
    let x = painel.x + 30.0;
    let largura = (painel.w - 60.0).min(880.0);
    g.texto("ATUALIZAÇÕES", Estilo::Titulo, Ret::new(x - 2.0, painel.y + 18.0, 500.0, 40.0), Alinha::Esq, TEXTO);
    let mut y = painel.y + 78.0;
    g.texto(&format!("Versão instalada: v{}", d.versao), Estilo::Forte, Ret::new(x, y, largura, 20.0), Alinha::Esq, OURO);
    y += 34.0;
    let a = d.atualizacao;
    let (cor, situacao) = if a.procurando {
        (APAGADO, "Procurando versão nova no GitHub…".to_owned())
    } else if let Some(v) = &a.nova {
        (OK, if v.nome == v.tag { format!("Nova versão: {}", v.tag) } else { format!("Nova versão: {} · {}", v.tag, v.nome) })
    } else if let Some(e) = &a.erro {
        (ERRO, format!("Não deu para procurar: {e}"))
    } else if a.conferido {
        (OK, "Você está na versão mais nova.".to_owned())
    } else {
        (APAGADO, "Ainda não procurou.".to_owned())
    };
    g.texto(&situacao, Estilo::Forte, Ret::new(x, y, largura, 20.0), Alinha::Esq, cor);
    y += 36.0;

    let livre = d.tarefa.is_none();
    let mut bx = x;
    if a.nova.is_some() && atualizar::configurada() {
        p.botao(Ret::new(bx, y, 230.0, 38.0), "ATUALIZAR AGORA", Tipo::Destaque, livre.then_some(Acao::Atualizar));
        bx += 242.0;
    }
    p.botao(Ret::new(bx, y, 200.0, 38.0), "PROCURAR AGORA", Tipo::Normal, (livre && !a.procurando).then_some(Acao::ProcurarAtualizacao));
    bx += 212.0;
    p.botao(Ret::new(bx, y, 220.0, 38.0), "ABRIR AS RELEASES", Tipo::Normal, Some(Acao::Abrir(atualizar::pagina_das_releases())));
    y += 50.0;
    p.botao(
        Ret::new(x, y, 330.0, 38.0),
        "ATUALIZAR DE UM ARQUIVO (.ZIP)",
        Tipo::Normal,
        (livre && atualizar::configurada()).then_some(Acao::AtualizarDeArquivo),
    );
    let manual = "Dá para atualizar pelo botão online ou por um .zip baixado à mão (das Releases ou passado por alguém), com o .zip.sig ao lado. Só pacotes assinados pela chave do AconteseNvidia e de versão mais nova são aceitos.";
    g.paragrafo(manual, Estilo::Pequeno, Ret::new(x + 346.0, y - 2.0, (largura - 346.0).max(200.0), 44.0), FRACO);
    y += 56.0;

    if let Some(t) = d.tarefa.filter(|t| t.nome == "atualizar") {
        bloco_tarefa(g, Ret::new(x, y, largura, 100.0), t, d.t);
        y += 100.0;
    }
    let pe = painel.baixo() - 92.0;
    let codigo_y = pe - 102.0;
    if let Some(v) = &a.nova
        && !v.notas.trim().is_empty()
    {
        g.texto("O QUE MUDOU", Estilo::Aba, Ret::new(x, y, 300.0, 18.0), Alinha::Esq, CIANO);
        y += 26.0;
        let notas: String = v.notas.chars().take(1500).collect();
        let caixa_notas = Ret::new(x, y, largura, (codigo_y - y - 12.0).max(0.0));
        g.recortar(caixa_notas);
        g.paragrafo(&notas, Estilo::Corpo, caixa_notas, APAGADO);
        g.soltar();
    }

    // O código aberto: o motor e o launcher, desta versão.
    g.texto("CÓDIGO ABERTO", Estilo::Aba, Ret::new(x, codigo_y, 300.0, 18.0), Alinha::Esq, CIANO);
    let sobre = if d.foto.codigo.is_some() {
        "O motor e o launcher são código aberto (GPL). O código está na pasta codigo-fonte, ao lado do launcher, e o desta versão também fica no GitHub: dá para editar, compilar e mandar melhorias."
    } else {
        "O motor e o launcher são código aberto (GPL). O código desta versão fica no GitHub: dá para baixar, editar, compilar e mandar melhorias."
    };
    g.paragrafo(sobre, Estilo::Pequeno, Ret::new(x, codigo_y + 24.0, largura, 36.0), APAGADO);
    let mut bx = x;
    if let Some(pasta) = &d.foto.codigo {
        p.botao(Ret::new(bx, codigo_y + 64.0, 262.0, 32.0), "ABRIR A PASTA DO CÓDIGO", Tipo::Normal, Some(Acao::Abrir(pasta.clone())));
        bx += 274.0;
    }
    p.botao(Ret::new(bx, codigo_y + 64.0, 176.0, 32.0), "VER NO GITHUB", Tipo::Normal, Some(Acao::Abrir(atualizar::pagina_do_codigo())));
    bx += 188.0;
    p.botao(Ret::new(bx, codigo_y + 64.0, 196.0, 32.0), "BAIXAR O CÓDIGO", Tipo::Normal, Some(Acao::Abrir(atualizar::zip_do_codigo())));
    let explica = if atualizar::configurada() {
        "As versões vêm das Releases do repositório no GitHub. O launcher baixa o pacote e só instala se a assinatura dele bater com a chave embutida aqui: um pacote alterado no caminho é recusado e nada é trocado. Depois de atualizar, ele reabre sozinho."
    } else {
        "Esta versão ainda não instala sozinha: quando houver versão nova, baixe nas Releases. A partir da primeira Release assinada, o botão ATUALIZAR AGORA baixa, confere a assinatura, troca os arquivos e reabre o launcher."
    };
    g.paragrafo(explica, Estilo::Pequeno, Ret::new(x, pe, largura, 80.0), FRACO);
}

/// LOG: os últimos logs e o fim do mais recente.
pub fn log(p: &mut Pintor, d: &Dados, w: f32, h: f32) {
    let g = p.g;
    let painel = Ret::new(32.0, TOPO + 10.0, w - 64.0, h - TOPO - RODAPE - 22.0);
    caixa(g, painel);
    g.texto("LOG", Estilo::Titulo, Ret::new(painel.x + 28.0, painel.y + 18.0, 300.0, 40.0), Alinha::Esq, TEXTO);
    let sub = "Um log por partida e por preparo de shaders. Clique num deles para abrir.";
    g.texto(sub, Estilo::Pequeno, Ret::new(painel.x + 30.0, painel.y + 60.0, painel.w - 300.0, 18.0), Alinha::Esq, APAGADO);
    let lista = Ret::new(painel.x + 22.0, painel.y + 96.0, 360.0, painel.h - 118.0);
    if d.log.lista.is_empty() {
        g.texto("Nenhum log ainda.", Estilo::Corpo, Ret::new(lista.x + 8.0, lista.y, lista.w, 20.0), Alinha::Esq, FRACO);
    }
    let mut y = lista.y;
    for (nome, caminho, detalhe) in &d.log.lista {
        if y + 44.0 > lista.baixo() {
            break;
        }
        let r = Ret::new(lista.x, y, lista.w, 42.0);
        let (sobre, foco) = p.alvo(r, Acao::Abrir(caminho.clone()), true);
        if sobre || foco {
            g.arredondado(r, 5.0, BRANCO.a(0.06));
        }
        if foco {
            g.contorno(r, 5.0, CIANO, 1.5);
        }
        g.texto(nome, Estilo::Mono, Ret::new(r.x + 10.0, y + 5.0, r.w - 20.0, 16.0), Alinha::Esq, TEXTO);
        g.texto(detalhe, Estilo::Pequeno, Ret::new(r.x + 10.0, y + 22.0, r.w - 20.0, 16.0), Alinha::Esq, FRACO);
        y += 46.0;
    }
    let fim = Ret::new(lista.direita() + 22.0, painel.y + 96.0, painel.direita() - lista.direita() - 44.0, painel.h - 118.0);
    g.arredondado(fim, 6.0, FUNDO.a(0.6));
    let (nome, linhas) = &d.log.cauda;
    g.texto(&format!("FIM DE {nome}"), Estilo::Botao, Ret::new(fim.x + 14.0, fim.y + 10.0, fim.w - 28.0, 16.0), Alinha::Esq, CIANO);
    g.recortar(Ret::new(fim.x, fim.y + 32.0, fim.w, fim.h - 40.0));
    let cabem = ((fim.h - 44.0) / 16.0).max(0.0) as usize;
    let inicio = linhas.len().saturating_sub(cabem);
    for (i, l) in linhas[inicio..].iter().enumerate() {
        let r = Ret::new(fim.x + 14.0, fim.y + 34.0 + i as f32 * 16.0, fim.w - 28.0, 16.0);
        g.texto(l, Estilo::Mono, r, Alinha::Esq, APAGADO);
    }
    g.soltar();
    let pasta = d.log.pasta.clone();
    p.botao(Ret::new(painel.direita() - 222.0, painel.y + 24.0, 196.0, 36.0), "ABRIR A PASTA", Tipo::Normal, Some(Acao::Abrir(pasta)));
}
