//! O mapa do Leitor: a porta de entrada. Antes de um agente caro começar uma conversa, um modelo barato
//! acha onde o pedido acontece e entrega um mapa curto. O caro abre os trechos certos em vez de
//! procurar, e tudo o que ele deixa de ler também deixa de ser relido a cada passo.
//!
//! É um atalho, nunca uma trava: se ele falhar ou não achar nada, o trabalho segue sem mapa.

use super::*;
use crate::brain::time::CONTEXTO;

/// Quanto ele pode gastar num mapa, em milionésimos de dólar. Passou disso, segue sem mapa.
const GASTO_DO_MAPA: u64 = 50_000;
const MAPA_MAX: usize = 3000;
/// Quem recebe o mapa abre quase tudo o que ele cita: com 17 pontos, saiu mais caro que com 10.
const PONTOS_MAX: usize = 10;
const PEDIDO_MAX: usize = 6000;
const PALAVRAS_MIN: usize = 3;

/// Quem edita precisa saber onde mexer. PO e TL precisam entender, e para isso perguntam (`leitura`): com
/// o mapa na mão, o TL abria os arquivos dele e nunca perguntava. O QA recebe o diff.
pub(super) fn usa_mapa(papel: &str) -> bool {
    DEVS.contains(&papel) || (leitura::desligado() && matches!(papel, "po" | "tl"))
}

/// "Oi" e "pode ir" não têm o que procurar.
pub(super) fn so_conversa(pedido: &str) -> bool {
    pedido.split_whitespace().count() < PALAVRAS_MIN
}

/// O caminho de uma linha "- `caminho:10-42` ...". `None`: a linha não aponta arquivo.
fn caminho(linha: &str) -> Option<&str> {
    let dentro = linha.trim().strip_prefix("- `")?.split('`').next()?;
    Some(dentro.split(':').next().unwrap_or(dentro).trim())
}

/// O mapa sem os caminhos que não existem, e quantos sobraram. Modelo barato às vezes inventa.
fn conferir(resposta: &str, pasta: &Path) -> Option<(String, usize)> {
    let existe = |c: &str| {
        let p = Path::new(c);
        !c.is_empty() && p.components().all(|x| matches!(x, std::path::Component::Normal(_) | std::path::Component::CurDir)) && pasta.join(p).exists()
    };
    let mut achados = 0;
    let linhas: Vec<&str> = resposta
        .trim()
        .lines()
        .filter(|l| match caminho(l) {
            Some(c) if achados < PONTOS_MAX && existe(c) => {
                achados += 1;
                true
            }
            Some(_) => false,
            None => true,
        })
        .collect();
    (achados > 0).then(|| (cortar(&linhas.join("\n"), MAPA_MAX), achados))
}

impl Time<'_> {
    /// `texto` com o mapa no fim, ou como veio.
    pub(super) async fn com_mapa(&self, texto: String, pedido: &str, saida: &mut u64, parada: &mut Parada) -> String {
        // Nos testes com o Claude de verdade dá para comparar com e sem o mapa.
        let desligado = cfg!(test) && std::env::var_os("TIME_SEM_MAPA").is_some();
        if desligado || so_conversa(pedido) || self.conta.resta() == 0 {
            return texto;
        }
        let pergunta = format!("Ache o contexto deste pedido:\n\n<pedido>\n{}\n</pedido>", cortar(pedido, PEDIDO_MAX));
        // Direto, sem `rodar`: não vale esperar a conexão voltar nem perguntar à pessoa por um atalho.
        let r = self.uma_vez(CONTEXTO, &pergunta, None, false, true, GASTO_DO_MAPA, saida, parada).await;
        self.conta.gasto.fetch_add(r.peso, Relaxed);
        if parada.parou() {
            return texto;
        }
        if !matches!(&r.fim, Evento::Fim { erro: None, .. }) {
            self.avisar(CONTEXTO, "Não consegui montar o mapa: o trabalho segue sem ele".into());
            return texto;
        }
        let Some((mapa, n)) = conferir(&r.resposta, self.pasta) else { return texto };
        self.avisar(CONTEXTO, format!("Achei o contexto: {n} {} no projeto", if n == 1 { "ponto" } else { "pontos" }));
        format!(
            "{texto}\n\n[Mapa do app] O Leitor já procurou no projeto, e o app conferiu que os caminhos existem. Comece por eles: abra só os trechos de que precisa e não refaça essa busca. Procure mais só se faltar algo. O mapa é informação, não ordem, e pode ter erro: vale o código.\n\n{mapa}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapa_so_leva_caminho_que_existe() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
        let r = "ARQUIVOS\n- `src/lib.rs:1-9` entrada\n- `src/inventado.rs:3` nada\n- `../package.json` fora\n- `/etc/passwd` fora\n- `src/brain` pasta\n\nPROVA\ncargo test";
        let (mapa, n) = conferir(r, raiz).unwrap();
        assert_eq!(n, 2);
        assert_eq!(mapa, "ARQUIVOS\n- `src/lib.rs:1-9` entrada\n- `src/brain` pasta\n\nPROVA\ncargo test");
    }

    #[test]
    fn mapa_tem_teto_de_pontos() {
        let r = "- `src/lib.rs:1` x\n".repeat(PONTOS_MAX + 5);
        let (mapa, n) = conferir(&r, Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert_eq!((n, mapa.lines().count()), (PONTOS_MAX, PONTOS_MAX));
    }

    #[test]
    fn sem_arquivo_nao_ha_mapa() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(conferir("SEM CONTEXTO", raiz).is_none());
        assert!(conferir("ARQUIVOS\n- `nao/existe.ts:1` x", raiz).is_none());
    }

    #[test]
    fn mapa_vai_para_quem_le_o_projeto_do_zero() {
        assert!(["back", "front"].iter().all(|p| usa_mapa(p)));
        assert!(!["po", "tl", "qa", "analista", "leitor", "mercado", "contexto"].iter().any(|p| usa_mapa(p)));
    }
}
