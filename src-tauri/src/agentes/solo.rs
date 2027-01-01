//! Um agente só: a entrega inteira numa conversa. Os papéis entram como skills, no meio dela, porque
//! trocar de agente, modelo ou prompt obriga a ler o projeto de novo e a regravar o cache.
//!
//! O app cuida do que não precisa de modelo: repete a prova e devolve o erro, chama o QA (em conversa
//! nova) quando a mudança é de risco, e troca de conversa pelo plano gravado quando ela cresce.

use super::*;
use crate::agentes::{gravar_observacao, CHEIO};
use crate::brain::time::SOLO;

/// Reprovações do QA antes de a pessoa entrar.
const REPROVACOES_SO: usize = 2;
/// Trocas de conversa numa mensagem. Só um freio.
const TROCAS: usize = 6;

/// O pedido que vem depois de a conversa encher. `uma_vez` o reconhece e não corta de novo.
pub(super) const GUARDAR: &str = "[Aviso do app] A conversa ficou grande e vai continuar em outra, que não vê nada desta. Não avance no trabalho. Grave agora o plano com doc_write: o pedido e as decisões da pessoa, o que está pronto (caminhos), o contrato que ficou (rotas, campos, erros), o que falta, na ordem, e o comando de prova. Depois responda só \"Plano gravado\".";

/// Caminho com um destes pedaços é mudança de risco.
const RISCO: &[&str] = &["auth", "login", "senha", "password", "oauth", "jwt", "permiss", "payment", "pagamento", "billing", "cobranca", "checkout", "migration", "migrac", "webhook"];

/// O que o agente declarou no fim da resposta.
#[derive(Debug, Default, PartialEq)]
struct Entrega {
    provas: Vec<String>,
    sem_prova: Option<String>,
    risco: Option<String>,
}

fn ler_entrega(resposta: &str) -> Entrega {
    let mut e = Entrega::default();
    for l in resposta.lines() {
        let l = l.trim().trim_start_matches(['-', '*', '#', '`', ' ']);
        if let Some(p) = l.strip_prefix("PROVA:") {
            let p = p.trim().trim_matches(['*', ' ']);
            if p.to_lowercase().starts_with("nenhuma") {
                e.sem_prova = Some(p.to_string());
            } else {
                // Entre crases, só o comando: o que vem depois é comentário.
                let c = p.split('`').nth(1).unwrap_or(p).trim();
                if !c.is_empty() {
                    e.provas.push(c.to_string());
                }
            }
        } else if let Some(r) = l.strip_prefix("RISCO:") {
            let r = r.trim().trim_matches(['*', ' ']);
            if !r.is_empty() && !r.to_lowercase().starts_with("nenhum") {
                e.risco = Some(r.to_string());
            }
        }
    }
    e
}

fn e_documento(caminho: &str) -> bool {
    [".md", ".mdx", ".txt"].iter().any(|f| caminho.to_lowercase().ends_with(f))
}

/// O primeiro arquivo de código que mexe em algo sensível.
fn arquivo_de_risco(mudados: &[String]) -> Option<&String> {
    mudados.iter().filter(|c| !e_documento(c)).find(|c| {
        let c = c.to_lowercase().replace("author", "");
        RISCO.iter().any(|r| c.contains(r))
    })
}

/// O comando como o app o viu rodar, sem o que só cortava a saída (`2>&1 | tail`). Só se repete o que a
/// pessoa já permitiu; o app repete sem o cano, que esconderia a falha.
fn visto(conferencia: &Conferencia, prova: &str) -> Option<String> {
    let normal = |s: &str| s.split_whitespace().filter(|p| *p != "2>&1").collect::<Vec<_>>().join(" ");
    let alvo = normal(prova);
    if alvo.contains(['|', ';']) {
        return None;
    }
    let mut l: Vec<String> = conferencia
        .ultimos
        .keys()
        .flat_map(|c| c.split([';', '\n']))
        .map(|c| normal(c.split('|').next().unwrap_or("")))
        .filter(|c| *c == alvo || c.split("&&").any(|p| normal(p) == alvo))
        .collect();
    l.sort();
    l.into_iter().next()
}

impl Time<'_> {
    /// A sessão só serve ao modo que a abriu: o prompt e as ferramentas são outros.
    pub(super) async fn sessao_do_modo(&self, so: bool, sessao: Option<String>) -> Option<String> {
        let (s, id) = (sessao?, self.id(SOLO));
        let procurada = s.clone();
        let dono = brain(move |b| b.session_agent(&procurada)).await.ok().flatten();
        ((dono.as_deref() == Some(id.as_str())) == so).then_some(s)
    }

    /// Uma mensagem da pessoa no modo de um agente. Devolve o evento final da conversa.
    pub async fn conduzir_so(&self, texto: &str, sessao: Option<String>, parada: &mut Parada) -> Evento {
        // Número negativo: não se confunde com o de uma tarefa.
        let id = -(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as i64));
        let pasta = self.pasta.to_path_buf();
        let foto = tauri::async_runtime::spawn_blocking(move || pontos::abrir(&pasta, id).ok()).await.ok().flatten();
        let fim = self.entregar(texto, sessao, foto.map(|n| (id, n)), parada).await;
        if let Some(n) = foto {
            let pasta = self.pasta.to_path_buf();
            // Conversa sem mudança não deixa rastro no repositório.
            let _ = tauri::async_runtime::spawn_blocking(move || {
                pontos::fechar(&pasta, id, n)?;
                if pontos::mudados(&pasta, id, n)?.is_empty() { pontos::descartar(&pasta, id, n) } else { Ok(()) }
            })
            .await;
        }
        fim
    }

    async fn entregar(&self, pedido: &str, sessao: Option<String>, foto: Option<(i64, u32)>, parada: &mut Parada) -> Evento {
        let mut saida = 0;
        let havia = sessao.is_some();
        let mut sessao = self.sessao_do_modo(true, sessao).await;
        let mut texto = pedido.to_string();
        if havia && sessao.is_none() {
            texto.push_str("\n\n[Aviso do app] A conversa anterior foi com o time e você não a vê. Se este pedido depende dela, consulte os documentos com doc_read (plano, escopo, arquitetura) ou pergunte.");
        }
        if sessao.is_none() {
            if let Some(m) = self.memoria(SOLO, pedido, true).await {
                texto.push_str(&format!("\n\n{m}"));
            }
            if let Some(f) = self.ferramentas(SOLO, pedido, true).await {
                texto.push_str(&format!("\n\n{f}"));
            }
            texto = self.com_mapa(texto, pedido, &mut saida, parada).await;
        }
        let testes_antes = self.testes().await;
        let mut conferencia = Conferencia::default();
        let (mut tentativas, mut reprovacoes) = (0, 0);
        let (mut editados, mut sessao_qa): (Vec<String>, Option<String>) = (vec![], None);
        loop {
            let r = self.rodar_so(pedido, &texto, &mut sessao, &mut saida, parada).await;
            if !matches!(&r.fim, Evento::Fim { erro: None, .. }) {
                return r.fim;
            }
            conferencia.somar(r.conferencia);
            editados.extend(r.atividade.arquivos.iter().filter(|a| a.editado).map(|a| a.nome.clone()));
            let mudados = self.mudados(foto, &editados).await;
            if mudados.iter().all(|c| e_documento(c)) {
                return r.fim;
            }

            let entrega = ler_entrega(&r.resposta);
            match self.provar(&entrega, &conferencia, r.tarefa, parada).await {
                Err(()) => return Evento::Fim { sessao, erro: Some("Interrompido".into()), bloqueios: vec![] },
                Ok(Some(falta)) => {
                    tentativas += 1;
                    if tentativas < TENTATIVAS && sessao.is_some() {
                        self.avisar(SOLO, "O app devolveu: a prova ainda não passou".into());
                        texto = falta;
                        continue;
                    }
                    self.avisar(SOLO, format!("Aviso do app: não vi a prova passar em {tentativas} tentativas. Confira antes de usar"));
                    return r.fim;
                }
                Ok(None) => {}
            }
            let mexidos = prova::testes_mexidos(&testes_antes, &self.testes().await);
            if !mexidos.is_empty() {
                self.avisar(SOLO, format!("Aviso do app: testes que já existiam mudaram: {}", cortar(&mexidos.join(", "), 400)));
            }

            let Some(motivo) = entrega.risco.clone().or_else(|| arquivo_de_risco(&mudados).map(|c| format!("mexe em {c}"))) else {
                return r.fim;
            };
            self.avisar(SOLO, format!("Mudança de risco ({}): o QA vai conferir", cortar(&motivo, 160)));
            let para_qa = self.para_o_qa(pedido, &r.resposta, &mudados, &mexidos, foto, sessao_qa.is_some());
            let q = self.rodar("qa", &para_qa, sessao_qa.as_deref(), false, &mut saida, parada).await;
            match &q.fim {
                Evento::Fim { erro: None, sessao: s, .. } => sessao_qa = s.clone().or(sessao_qa),
                Evento::Fim { erro: Some(e), .. } | Evento::Erro { mensagem: e } => return Evento::Fim { sessao, erro: Some(e.clone()), bloqueios: vec![] },
                _ => return r.fim,
            }
            match veredito(&q.resposta) {
                Some(Veredito::Aprovado) => {
                    self.avisar("qa", match q.conferencia.falta() {
                        Some(f) => format!("Aviso do app: o QA aprovou, mas {f}. Confira antes de usar"),
                        None => "Aprovou a mudança".into(),
                    });
                    return r.fim;
                }
                Some(Veredito::Reprovado(_)) => {
                    reprovacoes += 1;
                    if reprovacoes > REPROVACOES_SO || sessao.is_none() {
                        self.avisar("qa", format!("Reprovou {reprovacoes} vezes. Leia o parecer e diga como seguir"));
                        return r.fim;
                    }
                    self.avisar("qa", "Reprovou: volta para corrigir".into());
                    texto = format!("O QA conferiu em outra conversa e reprovou. Corrija o que proceder; se discordar de algo, explique. Termine com PROVA: de novo.\n\n{}", cortar(&q.resposta, PARECER_MAX));
                    tentativas = 0;
                }
                None => {
                    self.avisar("qa", "Não chegou a um veredito: a mudança segue sem conferência".into());
                    return r.fim;
                }
            }
        }
    }

    /// Roda o agente até ele responder, trocando de conversa quando ela enche.
    async fn rodar_so(&self, pedido: &str, texto: &str, sessao: &mut Option<String>, saida: &mut u64, parada: &mut Parada) -> Resultado {
        let (mut texto, mut conferencia, mut editados) = (texto.to_string(), Conferencia::default(), vec![]);
        for _ in 0..TROCAS {
            let mut r = self.rodar(SOLO, &texto, sessao.as_deref(), false, saida, parada).await;
            conferencia.somar(std::mem::take(&mut r.conferencia));
            editados.append(&mut r.atividade.arquivos);
            let cheia = matches!(&r.fim, Evento::Fim { erro: Some(e), .. } if e == CHEIO);
            if !cheia {
                if let Evento::Fim { sessao: Some(s), .. } = &r.fim {
                    *sessao = Some(s.clone());
                }
                r.conferencia = conferencia;
                r.atividade.arquivos = editados;
                return r;
            }
            self.avisar(SOLO, "A conversa cresceu: vou gravar o plano e continuar em uma nova, para não reler tudo a cada passo".into());
            let ver = || {
                let projeto = self.projeto.to_string();
                brain(move |b| b.doc_stamp(&projeto, "plano"))
            };
            let antes = ver().await.ok().flatten();
            let Some(velha) = r.sessao_vista.filter(|s| sessao_existe(s)) else {
                return Evento::Erro { mensagem: "A conversa encheu e não consegui retomá-la para gravar o plano".into() }.into();
            };
            let g = self.rodar(SOLO, GUARDAR, Some(&velha), false, saida, parada).await;
            if !matches!(&g.fim, Evento::Fim { erro: None, .. }) {
                return g;
            }
            // Sem plano novo, vale o que ele escreveu na resposta.
            let plano = ver().await.ok().flatten().filter(|p| antes.as_ref() != Some(p)).map_or(g.resposta, |p| p.2);
            *sessao = None;
            texto = format!("Você está continuando uma entrega que começou em outra conversa. O código já tem o que está marcado como pronto: não refaça nem leia tudo de novo.\n\nPedido da pessoa:\n{pedido}\n\nPlano gravado:\n{plano}\n\nSiga do que falta.");
        }
        Evento::Erro { mensagem: format!("A entrega passou de {TROCAS} conversas. Divida o pedido e mande a próxima parte") }.into()
    }

    /// O que mudou desde o começo da mensagem. Sem git, o que o app viu ele editar.
    async fn mudados(&self, foto: Option<(i64, u32)>, editados: &[String]) -> Vec<String> {
        let Some((id, n)) = foto else { return editados.to_vec() };
        let pasta = self.pasta.to_path_buf();
        let r = tauri::async_runtime::spawn_blocking(move || pontos::fechar(&pasta, id, n).and_then(|_| pontos::mudados(&pasta, id, n))).await;
        r.ok().and_then(Result::ok).unwrap_or_else(|| editados.to_vec())
    }

    /// Repete a prova. `Ok(Some(texto))`: o que devolver ao agente. `Err`: a pessoa parou.
    async fn provar(&self, e: &Entrega, conferencia: &Conferencia, tentativa: Option<i64>, parada: &mut Parada) -> Result<Option<String>, ()> {
        if e.provas.is_empty() {
            if let Some(m) = &e.sem_prova {
                self.avisar(SOLO, format!("Sem prova automática: {}", cortar(m, 200)));
                return Ok(None);
            }
            return Ok(Some("[Aviso do app] Você mudou código e não disse como provar. Rode o teste do projeto que cobre a mudança, sozinho, e termine com uma linha `PROVA: comando`. Se não existe teste nem build que sirva, termine com `PROVA: nenhuma (motivo)`.".into()));
        }
        for (i, prova) in e.provas.iter().enumerate() {
            let Some(v) = visto(conferencia, prova) else {
                return Ok(Some(format!("[Aviso do app] Não vi `{prova}` rodar. Rode exatamente esse comando, sem `|` nem `;`, e repita a linha PROVA:. Só reconheço teste e build; se não há um que sirva, use `PROVA: nenhuma (motivo)`.")));
            };
            let comando = prova::comando_para_repetir(&v, prova);
            self.avisar(SOLO, format!("O app está conferindo: `{}`", cortar(&comando, 200)));
            let (texto, erro) = match prova::rodar(&comando, self.pasta, parada).await {
                prova::Rodada::Interrompido => return Err(()),
                prova::Rodada::NaoDeu(m) => {
                    self.avisar(SOLO, format!("Aviso do app: não consegui repetir a prova ({})", cortar(&m, 300)));
                    continue;
                }
                prova::Rodada::Saiu { texto, erro } => (texto, erro),
            };
            let o = observador::observar(&comando, &texto, erro);
            let falhou = erro || o.as_ref().is_some_and(|o| o.status == "FAIL");
            if let (Some(o), Some(t), Ok(dados)) = (o, tentativa, self.app.path().app_data_dir()) {
                let (projeto, quem, pasta) = (self.projeto.to_string(), self.id(SOLO), self.pasta.to_path_buf());
                // Longe dos números que o observador dá aos comandos do agente.
                let n = 9000 + i as u32;
                let _ = tauri::async_runtime::spawn_blocking(move || gravar_observacao(dados, t, &projeto, &quem, &pasta, n, &o)).await;
            }
            if falhou {
                let n = texto.chars().count();
                let fim: String = texto.chars().skip(n.saturating_sub(1500)).collect();
                return Ok(Some(format!("[Aviso do app] Rodei `{comando}` na raiz do projeto, depois de você terminar, e não passou:\n\n{fim}\n\nCorrija, rode de novo e repita a linha PROVA:. Se o comando precisa de outra pasta, rode `cd pasta && comando`, com a pasta a partir da raiz, e use-o inteiro na PROVA:.")));
            }
            self.avisar(SOLO, "A prova passou".into());
        }
        Ok(None)
    }

    fn para_o_qa(&self, pedido: &str, resposta: &str, mudados: &[String], mexidos: &[String], foto: Option<(i64, u32)>, de_novo: bool) -> String {
        let mut t = if de_novo {
            format!("O desenvolvedor corrigiu. Confira de novo o que você reprovou e o que a correção pode ter quebrado.\n\nRecado dele:\n{}", cortar(resposta, PARECER_MAX))
        } else {
            format!("Confira esta mudança. Leia o que mudou e o que ela afeta, não o projeto inteiro.\n\nO pedido da pessoa, que é o critério:\n{}\n\nRecado de quem fez:\n{}", cortar(pedido, 4000), cortar(resposta, PARECER_MAX))
        };
        t.push_str(&format!("\n\nArquivos mudados:\n{}", cortar(&mudados.join("\n"), 2000)));
        if let Some((id, n)) = foto {
            t.push_str(&format!("\n\nSó esta mudança, arquivo novo incluído:\n`{}`", pontos::comando_de_diff(id, n)));
        }
        if !mexidos.is_empty() {
            t.push_str(&format!("\n\nTestes que já existiam e mudaram: {}. Veja se ficaram mais fracos.", cortar(&mexidos.join(", "), 400)));
        }
        t.push_str("\n\nEsta entrega não tem número de tarefa: se reprovar, deixe a lista de tarefas vazia.");
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(l: &[&str]) -> Conferencia {
        Conferencia { exercitou: true, ultimos: l.iter().map(|c| (c.to_string(), true)).collect() }
    }

    #[test]
    fn le_a_prova_e_o_risco_do_fim_da_resposta() {
        let e = ler_entrega("Pronto.\n\n**PROVA:** `npm test` (passou)\n- PROVA: cd api && go test ./...\nRISCO: nenhum");
        // O negrito fecha depois dos dois-pontos.
        assert_eq!(e.provas, ["npm test", "cd api && go test ./..."]);
        assert_eq!((e.sem_prova, e.risco), (None, None));
        let e = ler_entrega("PROVA: nenhuma (só texto)\nRISCO: muda o login");
        assert!(e.provas.is_empty() && e.sem_prova.is_some());
        assert_eq!(e.risco.as_deref(), Some("muda o login"));
        assert_eq!(ler_entrega("A PROVA: não conta no meio"), Entrega::default());
    }

    #[test]
    fn so_repete_o_que_viu_rodar() {
        let c = conf(&["cd web && npm test", "go test ./..."]);
        assert_eq!(visto(&c, "npm  test").unwrap(), "cd web && npm test");
        assert_eq!(visto(&c, "cd web && npm test").unwrap(), "cd web && npm test");
        assert!(visto(&c, "npm run build").is_none());
        assert_eq!(visto(&conf(&["cd web && npm test 2>&1 | tail -40"]), "npm test").unwrap(), "cd web && npm test");
        assert_eq!(visto(&conf(&["npm test 2>&1 | tail; git status"]), "npm test").unwrap(), "npm test");
        assert!(visto(&conf(&["npm test | tail"]), "npm test | tail").is_none(), "o cano esconde a falha");
    }

    #[test]
    fn risco_vem_do_codigo_e_nao_do_documento() {
        let r = |l: &[&str]| arquivo_de_risco(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>()).cloned();
        assert_eq!(r(&["docs/login.md", "src/author.ts", "src/a.ts"]), None);
        assert_eq!(r(&["src/a.ts", "prisma/migrations/1/x.sql"]).as_deref(), Some("prisma/migrations/1/x.sql"));
        assert!(r(&["src/Auth/guard.ts"]).is_some());
    }
}
