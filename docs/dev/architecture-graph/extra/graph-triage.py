import os
import sqlite3, collections

# Each key is a baseline target and a distinguishing module verified in the source map.
triage = [
    (
        "client-core",
        "sync::member_controls",
        "Membros e revisão de papéis",
        "Migração local",
        "O contexto constrói opções e a mutação reabre o contexto antes da escrita. A função de opções só precisa dos dados projetados e dos nomes públicos dos papéis.",
        "Unificar os nomes na saída DTO e manter o comando com as outras mutações. Exercitar adição, remoção, owner e revisão obsoleta.",
    ),
    (
        "client-core",
        "link_pickup",
        "Retirada de vínculo",
        "Migração local",
        "O supervisor possui a chave revogável, chama fetch_link_box e fornece a implementação do contrato PickupSigning consumido pelo transporte.",
        "Avaliar definir a interface mínima no consumidor de transporte. Preservar cancelamento, assinatura e deadline nos casos de pickup.",
    ),
    (
        "client-core",
        "net::session",
        "Sessão, transporte e sincronização",
        "Migração local",
        "A sessão chama dispatch, manutenção e leituras completas. Eles usam send/flush. O arco de volta é o loop de reconexão transport::run chamando session_with_retries.",
        "Devolver o laço ao dono da sessão. Preservar Flush/Stop, jitter, recusa bloqueada e duração do estado de publicação entre conexões.",
    ),
    (
        "client-core",
        "client_api::command",
        "Comandos e preferências de conversa",
        "Migração local",
        "O enum de comandos contém três entradas definidas no consumidor que despacha o próprio enum. Os nomes e opções de serde também alimentam os tipos TypeScript.",
        "Colocar os DTOs na família de tipos de entrada existente; verificar export de tipos, flags antigas, campos desconhecidos e chamadas nativas.",
    ),
    (
        "client-core",
        "engine",
        "Motor, projeções e adaptadores do cliente",
        "Dividir a investigação",
        "Engine contém NetState e PageCache; extensões em sync/pages implementam o próprio Engine. A API detém Engine e Net. A composição de uma mesma estrutura explica parte do componente. Outras arestas cruzam famílias de recursos.",
        "Examinar um contrato de cada vez, a partir das linhas de baseline_rust_cycle_refs. Evitar separar a transação/estado do Engine só para encurtar o grafo.",
    ),
    (
        "documents",
        "plan::commands",
        "Comandos, projeção e replay de planos",
        "Exige vetores de compatibilidade",
        "Replay e comandos usam os mesmos contêineres e operações de edição; a projeção lê texto desses contêineres e usa o ID estável de replay.",
        "Delimitar o dono das primitivas de documento após testar histórico, edição rica, causalidade, normalização e integridade.",
    ),
    (
        "miniapps",
        "deckcraft::registration",
        "Formato binário e registro DeckCraft",
        "Composição de catálogo",
        "Format seleciona EMPTY e available do registro; o próprio registro precisa de Format::Deckcraft para validar o pacote. O enum também despacha outros editores.",
        "Reexaminar a separação entre identificação de formato e despacho na próxima mudança de registro; guardar hashes dos recursos, ABI e seeds.",
    ),
    (
        "miniapps",
        "catalog",
        "Catálogo e especificações dos quatro editores",
        "Migração local",
        "O catálogo agrega spec de quatro registros. Cada registro retorna ao catálogo para construir ToolSpec por meio de crate::tool.",
        "Associar o construtor ao dono de ToolSpec. Comparar ordem e conteúdo serializado do catálogo antes/depois.",
    ),
    (
        "protocol",
        "complete_reads",
        "Frames e paginação negociada",
        "Composição de protocolo",
        "Frames encapsulam Request e Page. A leitura completa usa linhas de device/agent e traduz as linhas de volta para os Reply legados.",
        "Assembly::finish em complete_reads.rs devolve Reply legado para os consumidores de respostas completas. Preservar bytes dos frames e testar peers legados e paginados.",
    ),
    (
        "relay-admission",
        "managed_images::lock",
        "Autoridade de recuperação de imagens",
        "Exige testes de persistência",
        "Arquivo e lock partilham conversão de falha; state conhece Binding e SubjectUpdate e subjects lê a âncora de arquivo. As relações incluem checkpoint, trava e recuperação após falha.",
        "A conversão de erro pode ser tratada no dono do erro. Para o caminho completo, validar falhas entre gravações, reinício e paridade do estado selado.",
    ),
    (
        "types",
        "app_share",
        "Eventos, itens, concessões e compartilhamento",
        "Composição de tipos de domínio",
        "AppCurrentShare liga Grant, Seen e AppDoc. EventBody e ItemContent carregam os dados de compartilhamento. As referências descrevem modelos de wire relacionados.",
        "AppCurrentShare reúne AppDoc, Seen e Grant no mesmo evento. FileDoc preserva origens antigas no teste regular_legacy_file_bytes_omit_optional_app_origin_exactly em app_share.rs. Preservar esse vetor de bytes.",
    ),
    (
        "zoen-agentd",
        "citizen::profile",
        "Perfil do cidadão e especificação do host",
        "Migração local",
        "A aprovação do perfil recebe AgentSpec do host. O host qualifica o mesmo perfil e importa Avatar e CitizenRecord.",
        "Avaliar associar o tipo serializado AgentSpec ao perfil conservando os caminhos públicos e o JSON usado pelo host e pelo gate.",
    ),
    (
        "zoen-agentd",
        "router",
        "Roteamento e sandbox de ferramentas",
        "Migração local",
        "A decisão Route carrega SandboxSpec. O sandbox precisa do Tier definido com a política de roteamento. Trata-se de um contrato partilhado de execução.",
        "Avaliar a propriedade de Tier junto do contrato. Preservar ordem, nomes serde, capability e grants com os testes de roteamento/sandbox.",
    ),
    (
        "zoen-guestd",
        "browser",
        "Despacho do guest e vsock Linux",
        "Requer runtime específico",
        "O despachante Linux encaminha as chamadas do navegador; o navegador depende da conexão vsock ao host implementada em Linux.",
        "Isolar a conexão quando houver teste do backend Linux/vsock, incluindo a retomada de controle pelo usuário.",
    ),
    (
        "zoen-relay",
        "ownership::forward",
        "Encaminhamento, FDB, sessão e métricas",
        "Requer teste de serviços",
        "FdbLog usa Forwarder e o encaminhador consulta FdbLog. Ele lê limites dos frames de sessão. As métricas examinam contadores de append no FDB.",
        "Avaliar limites de protocolo e dono dos contadores separadamente. Exercitar append e encaminhamento com dois relays e FDB antes de modificar o fluxo.",
    ),
    (
        "zoen-relay",
        "agents",
        "Cidadania e revogação no banco",
        "Composição transacional",
        "O cadastro do primeiro dispositivo executa claim_citizen dentro da transação de cadastro. O módulo de agentes utiliza a rotina de revogação de dispositivo do banco.",
        "Preservar atomicidade de matrícula/revogação. Uma nova fronteira requer testes com Postgres e falhas de matrícula.",
    ),
    (
        "zoen-runtime",
        "continuity",
        "Continuidade e compromissos de operações nativas",
        "Exige testes de recuperação",
        "O inventário de continuidade computa compromissos de revisão/publicação/cancelamento. As operações usam histórico/inventário para validar as mesmas transições.",
        "Confirmar replays duráveis e compromissos byte a byte antes de mover primitivas comuns.",
    ),
    (
        "zoen-runtime",
        "finance",
        "Admissão, finanças e despacho de imagens",
        "Exige testes financeiros e de falha",
        "FreshAdmission, FreshClaim, DispatchCheckpoint, ActivationScope e Fence ligam a reserva financeira à admissão e execução. Uma transição parcial pode modificar a garantia de cobrança única.",
        "Validar concorrência, cancelamento e recuperação de despacho com a autoridade financeira atual.",
    ),
    (
        "zoen-runtime",
        "capture_codec",
        "Captura, admissão e tarefa de imagem",
        "Requer compatibilidade de dados",
        "Capture e Binding são tipos de admissão serializados pelo codec. A tarefa de imagem decodifica a captura e a admissão conhece ImageTask.",
        "Avaliar a propriedade de Capture/Binding com vetores históricos, limites e rejeição de capturas inválidas.",
    ),
]
db = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)


def components(table):
    result = collections.defaultdict(set)
    for target, idx, mod in db.execute("select target,component,module from " + table):
        result[target, idx].add(mod)
    return result


old = components("baseline_rust_cycles")
new = components("rust_cycles")
db.executescript(
    "DROP TABLE IF EXISTS rust_cycle_triage;CREATE TABLE rust_cycle_triage(target TEXT,baseline_component INTEGER,subject TEXT,assessment TEXT,reason TEXT,verification TEXT,current_status TEXT,current_components TEXT);"
)
for crate, anchor, subject, assessment, reason, verification in triage:
    identities = [
        (k, v) for k, v in old.items() if k[0].split("/")[0] == crate and anchor in v
    ]
    assert len(identities) == 1, (crate, anchor)
    (((t, idx), group),) = identities
    related = [(i, s) for (target, i), s in new.items() if target == t and group & s]
    same = any(group == s for i, s in related)
    status = "persiste" if same else ("reconfigurado" if related else "eliminado")
    db.execute(
        "insert into rust_cycle_triage values(?,?,?,?,?,?,?,?)",
        (
            t,
            idx,
            subject,
            assessment,
            reason,
            verification,
            status,
            ",".join(str(i) for i, s in related),
        ),
    )
assert db.execute("select count(*) from rust_cycle_triage").fetchone()[0] == len(old)
new_only = [
    (t, i)
    for (t, i), grp in new.items()
    if not any(t == other and grp & old_grp for (other, _), old_grp in old.items())
]
db.executescript(
    "DROP TABLE IF EXISTS rust_new_cycles;CREATE TABLE rust_new_cycles(target TEXT,component INTEGER);"
)
db.executemany("insert into rust_new_cycles values(?,?)", new_only)
db.commit()
db.execute("DROP TABLE IF EXISTS rust_current_component_changes")
db.execute(
    "CREATE TABLE rust_current_component_changes(target TEXT,component INTEGER,status TEXT,baseline_components TEXT,newly_cyclic_modules TEXT)"
)
for (t, i), group in new.items():
    related = [(j, s) for (target, j), s in old.items() if target == t and s & group]
    union = set().union(*(s for _, s in related))
    if not related:
        status = "novo"
    elif len(related) > 1:
        status = "reúne módulos de componentes anteriores"
    elif related[0][1] == group:
        status = "mesmos módulos"
    elif group > related[0][1]:
        status = "ampliado"
    elif group < related[0][1]:
        status = "subconjunto"
    else:
        status = "membros alterados"
    db.execute(
        "insert into rust_current_component_changes values(?,?,?,?,?)",
        (
            t,
            i,
            status,
            ",".join(str(j) for j, _ in related),
            ",".join(sorted(group - union)),
        ),
    )
db.commit()
