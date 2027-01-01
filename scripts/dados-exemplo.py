#!/usr/bin/env python3
"""Enche um Horlux de teste com dados inventados, sem encostar nos seus.

Uso: scripts/dados-exemplo.py PASTA   (precisa do binário: cd src-tauri && cargo build)
Depois: XDG_DATA_HOME=PASTA/dados HORLUX_BRAIN_DB=PASTA/brain.db npm run tauri dev"""
import json, os, random, sqlite3, subprocess, sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
ID = json.loads((RAIZ / "src-tauri/tauri.conf.json").read_text())["identifier"]
AGORA = datetime.now(timezone.utc).replace(microsecond=0)
random.seed(7)

AGENTES = [  # id, nome, projeto, forma, cor, fixado
    ("orion", "Orion", "loja", "triangulo", "#ff5a4d", 1), ("lia", "Lia", "design", "blob", "#bf5af2", 1),
    ("bento", "Bento", "pagamentos", "quadrado", "#0fb5d4", 1), ("mel", "Mel", "jogo-plataforma", "circulo", "#ffd60a", 0),
    ("time-loja", "Time Loja", "loja", "triangulo", "#bf5af2", 0)]
TIME = [("Maestro", "orquestrador", "triangulo", "#bf5af2", None), ("Back", "back", "quadrado", "#30d158", "sonnet"), ("Front", "front", "circulo", "#0a84ff", "sonnet"),
        ("QA", "qa", "gota", "#ffd60a", "sonnet"), ("Analista", "analista", "triangulo", "#40c8a8", "sonnet"), ("Leitor", "leitor", "circulo", "#a8b0bd", "haiku"),
        ("PO", "po", "circulo", "#ff9f0a", "sonnet"), ("TL", "tl", "quadrado", "#64d2ff", None), ("Mercado", "mercado", "blob", "#ff375f", "sonnet"),
        ("Dados", "dados", "gota", "#5e5ce6", "sonnet"), ("Designer", "designer", "blob", "#ff8ad8", "sonnet")]
# projeto: (agentes, assuntos no singular, escopos, pasta do código, quantas notas)
PROJETOS = {
    "loja": (["orion", "orion", "time-loja--front", "time-loja--back"], ["Carrinho", "Checkout", "Catálogo", "Busca", "Cupom", "Frete", "Estoque", "Favorito", "Avaliação"], ["feature:checkout", "feature:catalogo", "general"], "src/loja", 74),
    "pagamentos": (["bento"], ["Webhook", "Reembolso", "Assinatura", "Recibo", "Antifraude", "Conciliação", "Extrato"], ["feature:assinatura", "base"], "internal/pay", 50),
    "design": (["lia", "lia", "time-loja--designer"], ["Botão", "Campo", "Tabela", "Modal", "Menu", "Cartão", "Aviso"], ["base", "ref:cores"], "docs/design", 36),
    "jogo-plataforma": (["mel"], ["Pulo", "Câmera", "Colisão", "Chefe", "Inventário", "Som", "Mapa", "Save"], ["feature:fisica", "general"], "src/jogo", 82),
    "blog": (["orion"], ["Editor", "Feed", "Comentário", "Sitemap"], ["general"], "app/blog", 15)}
TIPOS = {"ARCHITECTURE": 12, "DECISION": 16, "CONTRACT": 7, "IMPLEMENTATION": 16, "CONVENTION": 18, "BUG": 16, "TASK": 11, "GENERAL": 4}
FRASES = {
    "ARCHITECTURE": ["{} fica num módulo próprio", "{} só fala com o banco pelo repositório", "{} roda fora da requisição"],
    "DECISION": ["{}: regra no servidor, não na tela", "{}: cache de 5 minutos em vez de tempo real", "{}: uma tabela só, com histórico", "{}: biblioteca padrão em vez de pacote novo"],
    "CONTRACT": ["{}: erro volta com código e mensagem", "{}: lista sempre paginada", "{}: valores em centavos"],
    "IMPLEMENTATION": ["{} com atualização otimista", "{} com testes de ponta a ponta", "{} com fila e nova tentativa", "{} por teclado"],
    "CONVENTION": ["{}: nome pelo papel, não pela aparência", "{}: datas sempre em UTC", "{}: texto curto e sem jargão", "{}: um estado vazio com ação"],
    "BUG": ["{} duplica com dois cliques rápidos", "{} falha quando a rede cai no meio", "{} perde o foco ao fechar", "{} arredonda errado no último item"],
    "TASK": ["{}: falta o teste de erro", "{}: medir antes de otimizar", "{}: revisar no celular"], "GENERAL": ["{}: onde procurar primeiro", "{}: termos que o time usa"]}


def hora(dias=0.0):
    return (AGORA - timedelta(days=dias)).strftime("%Y-%m-%d %H:%M:%S")


def cerebro(arq):
    c = sqlite3.connect(arq)
    poe = lambda t, **v: c.execute(f"INSERT INTO {t} ({','.join(v)}) VALUES ({','.join('?' * len(v))})", list(v.values())).lastrowid
    for i, n, p, forma, cor, fixo in AGENTES:
        time = json.dumps([dict(name=a, role=b, shape=f, color=k, model=m) for a, b, f, k, m in TIME]) if i.startswith("time") else None
        poe("agents", id=i, name=n, project=p, engine="claude-code", shape=forma, color=cor, pinned=fixo, folder=str(RAIZ), team=time)
    nid = 0
    notas = {p: [] for p in PROJETOS}
    def nota(p, tipo, titulo, texto, escopo, agente, dias, fontes, status="ACTIVE", prio=3):
        nonlocal nid
        nid += 1
        poe("memories", id=nid, project=p, scope=escopo, type=tipo, title=titulo, summary=texto.split(". ")[0][:160], content=texto, status=status, agent=agente,
            priority=prio, confidence=round(random.uniform(.55, .95), 2), created_at=hora(dias), updated_at=hora(dias))
        for f in fontes:
            poe("evidences", memory_id=nid, type="SOURCE_CODE", source_path=f, description=f"{f} sustenta esta nota", created_at=hora(dias))
        notas[p].append(nid)
        return nid
    for p, (agentes, assuntos, escopos, pasta, quantas) in PROJETOS.items():
        combos = [(t, f.format(a), a) for t, fs in FRASES.items() for f in fs for a in assuntos]
        pesos = [TIPOS[t] / (len(FRASES[t]) * len(assuntos)) for t, _, _ in combos]
        escolhidas = sorted(range(len(combos)), key=lambda i: random.random() ** (1 / pesos[i]), reverse=True)[:quantas]
        for i in escolhidas:
            t, titulo, a = combos[i]
            arq = f"{pasta}/{a.lower().replace('ã', 'a').replace('á', 'a').replace('ç', 'c').replace('õ', 'o').replace('â', 'a').replace('é', 'e')}"
            nota(p, t, titulo, f"{titulo}. Nota de exemplo, criada para mostrar o grafo cheio.", random.choice(escopos), random.choice(agentes),
                 random.choice([2, 3, 5, 6, 9, 12, 13, 19, 20, 27, 33, 34, 48, 61, 62, 75, 90]) + random.random() / 3,
                 [f"{arq}/{x}" for x in random.sample(["regras.ts", "index.ts", "teste.ts", "api.ts", "tipos.ts"], random.choice([1, 1, 2]))])
    d = nota("design", "CONVENTION", "Cores: token pelo papel, não pelo valor", "- O token diz **para que serve**: `texto-secundario`, nunca `cinza-600`.\n- Três camadas: valor bruto, papel e componente. Trocar o tema muda só a primeira.\n"
             "- Texto normal pede contraste de **4,5:1**; texto grande, 3:1.\n- Cor nunca é o único sinal: junte ícone ou texto.\n- Cor nova só entra se nenhum papel existente servir.",
             "base", "lia", 2, ["docs/design/cores.md", "src/tema/tokens.css"], prio=5)
    c.execute("INSERT INTO evidences (memory_id, type, source_ref, description) VALUES (?, 'DOCUMENTATION', 'https://www.w3.org/TR/WCAG22/#contrast-minimum', 'Contraste mínimo de 4,5:1 para texto')", (d,))
    for p, l in notas.items():
        for a, b in {tuple(random.sample(l, 2)) for _ in range(len(l) // 7)}:
            poe("memory_relations", from_id=a, to_id=b, type=random.choice(["SUPPORTS", "DEPENDS_ON", "RELATED_TO"]))
    poe("memory_relations", from_id=d, to_id=notas["loja"][3], type="SUPPORTS")
    for p, titulo in (("loja", "Frete grátis só vale acima de R$ 199"), ("pagamentos", "Webhook confere a assinatura antes de gravar")):
        n = nota(p, "DECISION", titulo, titulo + ". O arquivo que sustenta esta regra mudou.", "general", "orion", 8, [f"src/{p}/regras.ts"], "NEEDS_VERIFICATION", 5)
        poe("memory_status_events", memory_id=n, from_status="ACTIVE", to_status="NEEDS_VERIFICATION", reason=f"'src/{p}/regras.ts' mudou na tarefa #12")
    for titulo, area, quem, nota_dela in (("Cupom no checkout", "back", "back", 1), ("Campo de cupom na tela", "front", "front", 1), ("Conferir cupom vencido", "qa", "qa", 1), ("Frete por região", "back", "back", None)):
        poe("work_items", project="loja", title=titulo, acceptance="Passa nos critérios do escopo", status="DONE", area=area, assignee=f"time-loja--{quem}", rating=nota_dela, claimed_at=hora(4), finished_at=hora(3.9))
    for tipo, corpo in (("escopo", "# Cupom no checkout\n\n## Objetivo\nA pessoa aplica um cupom antes de pagar."), ("plano", "# Plano\n\n1. Regra no servidor\n2. Campo na tela\n3. Testes"), ("visual", "# Visual\n\nCampo recolhido, com um toque para abrir.")):
        poe("docs", project="loja", kind=tipo, body=corpo, author="time-loja--po")
    for n in range(46):
        ag, proj = random.choice([("time-loja--back", "loja"), ("time-loja--front", "loja"), ("time-loja--orquestrador", "loja"), ("orion", "loja"), ("bento", "pagamentos"), ("mel", "jogo-plataforma"), ("lia", "design")])
        dia, lido = random.uniform(.2, 26), random.randint(150_000, 1_900_000)
        poe("tasks", project=proj, agent=ag, session_id=f"exemplo-{n}", started_at=hora(dia), finished_at=hora(dia - random.uniform(.0005, .006)), outcome="ERROR" if n in (7, 31) else "DONE",
            tokens_in=random.randint(8, 60), tokens_cache_write=random.randint(20_000, 130_000), tokens_cache_read=lido, tokens_out=random.randint(900, 21_000), tokens_cache_5m=0,
            model=random.choice(["claude-sonnet-5-6", "claude-sonnet-5-6", "claude-opus-5-6"]), calls=random.randint(3, 40), compactions=0, context_peak=random.randint(40_000, 140_000), request=f"{ag}-{n}")
    c.commit()


def conversas(arq):
    c = sqlite3.connect(arq)
    c.executescript("""CREATE TABLE IF NOT EXISTS mensagens (seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, pet_id TEXT NOT NULL,
        tipo TEXT NOT NULL, de TEXT NOT NULL, texto TEXT NOT NULL, em TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sessoes (pet_id TEXT PRIMARY KEY, sessao TEXT NOT NULL);""")
    T = "time-loja"
    falas = [("mel", "usuario", "o personagem atravessa a parede quando cai rápido"), ("mel", "mel", "Achei: em queda rápida ele anda mais que a espessura da parede num quadro só. Dividi o movimento em passos e o teste passou."),
             ("lia", "usuario", "esse aviso está legível?"), ("lia", "lia", "O texto tem contraste 3,1:1 e precisa de 4,5:1. Troquei pelo token `texto-aviso`, que já existe."),
             ("bento", "usuario", "o webhook repetiu a cobrança?"), ("bento", "bento", "Não. Ele chegou duas vezes, mas a segunda foi ignorada pela chave de repetição."),
             ("orion", "usuario", "por que o frete é calculado no servidor?"), ("orion", "orion", "Está no cérebro: a regra muda por região, e na tela ela ficava desatualizada."),
             (T, "usuario", "quero cupom de desconto no checkout"), (T, f"{T}--orquestrador", "Vou ver o que já existe antes de dividir."), (T, f"{T}--orquestrador", "@Consultou o cérebro (search)"),
             (T, f"{T}--orquestrador", "Três tarefas:\n\n1. **Back:** regra do cupom no servidor\n2. **Front:** campo na tela de pagamento\n3. **QA:** cupom vencido, repetido e inválido"),
             (T, f"{T}--back", "@Editou src/loja/cupom/regras.ts"), (T, f"{T}--back", "@Rodou `npm test -- cupom`"), (T, f"{T}--back", "Regra pronta. 14 testes passaram."),
             (T, f"{T}--front", "@Editou src/loja/checkout/campo-cupom.tsx"), (T, f"{T}--front", "Campo pronto, com erro claro para cupom vencido."), (T, f"{T}--qa", "@Rodou `npm test`"),
             (T, f"{T}--qa", "**APROVADO.** Conferi os três casos rodando."), (T, f"{T}--orquestrador", "Cupom pronto e conferido. Quer que eu siga para o **frete por região**?")]
    for n, (pet, de, texto) in enumerate(falas):
        em = (AGORA - timedelta(minutes=6 * (len(falas) - n))).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        c.execute("INSERT INTO mensagens (id, pet_id, tipo, de, texto, em) VALUES (?,?,?,?,?,?)", (f"ex-{n}", pet, "atividade" if texto[0] == "@" else "texto", de, texto.lstrip("@"), em))
    c.commit()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    pasta = Path(sys.argv[1]).resolve()
    dados = pasta / "dados" / ID
    if (pasta / "brain.db").exists() or (dados / "conversas.db").exists():
        sys.exit("Essa pasta já tem um cérebro. Use uma vazia.")
    dados.mkdir(parents=True, exist_ok=True)
    alvo = Path(os.environ.get("CARGO_TARGET_DIR") or RAIZ / "src-tauri/target") / "debug" / ("horlux.exe" if os.name == "nt" else "horlux")
    if not alvo.exists():
        sys.exit("Falta compilar: cd src-tauri && cargo build")
    subprocess.run([str(alvo), "stats"], env={**os.environ, "HORLUX_BRAIN_DB": str(pasta / "brain.db"), "XDG_DATA_HOME": str(pasta / "dados")}, check=True, stdout=subprocess.DEVNULL)
    cerebro(pasta / "brain.db")
    conversas(dados / "conversas.db")
    print(f"Pronto. Abra com:\nXDG_DATA_HOME={pasta}/dados HORLUX_BRAIN_DB={pasta}/brain.db npm run tauri dev")
