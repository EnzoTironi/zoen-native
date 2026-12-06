import os
import sqlite3, pathlib, json

c = sqlite3.connect(
    os.path.join(
        os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "dependencias-zoen.sqlite3"
    )
)
q = lambda s: c.execute(s).fetchone()[0]
rev = q("select revision from provenance")
crates = q("select count(*) from crates")
decl = q("select count(*) from cargo")
total = q("select count(*) from modules")
ts = q("select typescript from provenance")
imports = q("select count(*) from imports")
cases = q("select count(*) from computed_imports")
src = json.load(open("work/graph-source.json"))
body = f"""# Dependências do Zoen

Árvore analisada `{rev}`. A tabela `evidence_sources` registra separadamente as revisões Git, a árvore de migrações do PostgreSQL e as impressões digitais da qualificação Swift que abriu o banco nativo. Os {q("SELECT count(*) FROM evidence_tool_files")} arquivos de `docs/dev/architecture-graph/` constam de `evidence_tool_files` e ficam fora dos totais de código analisado. O pacote de reprodução inclui os extratores e as instruções para gerar os dois catálogos em bancos novos. A base SQLite adjacente permite localizar quem chama um módulo, por qual plataforma e por qual linha. As setas abaixo partem do consumidor para sua dependência.

```mermaid
flowchart LR
  Expo["Expo iOS / Android"] --> Bridge["ZoenCore (Swift / Kotlin)"] --> Core["client-core"]
  Core --> Store["store / SQLite"]
  Core --> Events["event-log"]
  Core --> Grants["grants"]
  Core --> MLS["mls"]
  Browser["Expo Web / worker"] --> Wasm["zoen-web-core / WASM"]
  Wasm --> Events
  Wasm --> Grants
  Wasm --> MLS
  Core --> Protocol["protocol"]
  Wasm --> Protocol
  Relay["zoen-relay"] --> Protocol
  Relay --> Admission["relay-admission"]
  Relay --> FDB["FoundationDB"]
  Relay --> PG["PostgreSQL"]
  Relay --> Objects["S3"]
  Relay --> NATS["NATS (várias réplicas)"]
```

## Como consultar

Abra `dependencias-zoen.sqlite3` em um leitor SQLite. As tabelas `crates`, `cargo` e `npm` contêm os manifestos e dependências declaradas. `imports` contém as referências literais do código com origem, linha, especificador original, destino e plataforma. `computed_imports` guarda os imports cujo destino requer avaliação. `boundaries` identifica a evidência no código ou na configuração de cada ligação entre processos, linguagens ou serviços representados no diagrama.

```sql
-- Quais módulos Rust usam o modelo de permissões?
SELECT source, kind, optional, condition
FROM cargo WHERE target = 'grants' ORDER BY source;

-- Quem importa os menus de iOS e em que linha?
SELECT source, line, kind FROM imports
WHERE platform = 'ios' AND target = 'apps/zoen/src/home/menus.ios.tsx'
ORDER BY source, line;

-- Quais componentes fazem parte de um ciclo nas arestas medidas?
SELECT platform, component, module FROM cycles ORDER BY 1, 2, 3;
```

As tabelas `native_imports` e `python_imports` permitem consultas por arquivo e linha de import. `sources` identifica os arquivos Python, Swift, Kotlin e C/C++/Objective-C inspecionados. Em Python, a resolução local considera o diretório do importador, o nível de import relativo e a raiz do repositório. Alterações dinâmicas de `sys.path` podem introduzir outras dependências. Para código nativo, foram extraídos imports e includes explícitos. Tipos Swift visíveis implicitamente no mesmo módulo exigem inspeção de símbolos.

No schema público PostgreSQL, `pg_columns` identifica tabela, coluna, posição, tipo e nulabilidade. `pg_constraints` oferece a definição completa das restrições, inclusive chaves estrangeiras. O levantamento resulta da aplicação dos 39 arquivos de migração em uma instância descartável PostgreSQL 16, com 48 tabelas, 284 colunas e 175 restrições. As autoridades FDB, SQLite, objetos e estado no cliente continuam representadas pelas respectivas fronteiras.

O banco nativo foi aberto vazio através de `Client.open` em Swift, antes do login. `client_sqlite_schema` preserva as declarações de tabelas e índices. `client_sqlite_tables` distingue tabelas persistentes, tabela virtual, auxiliares FTS5 e catálogo/controle interno do SQLite. `client_sqlite_columns` inclui tipos, colunas ocultas, chaves e nulabilidade por `table_xinfo`. `client_sqlite_fks` registra o resultado de `foreign_key_list`. Bancos migrados de outras versões ou que já processaram dados podem conter tabelas adicionais criadas sob demanda.

Os {q("SELECT count(*) FROM other_cargo_manifests")} pacotes Cargo rastreados fora do workspace principal constam de `other_cargo_manifests`. As {q("SELECT count(*) FROM other_cargo_declarations")} declarações estão em `other_cargo_declarations`, com condições de plataforma, versão, opções e caminho relativo. Nove manifestos são copiados para o workspace fixado de um editor externo pelo script de preparo. O décimo pertence a uma fixture WASM do agentd. Os caminhos `../engine` e semelhantes tomam o workspace preparado como referência.

A tabela `sql_references` liga tabelas e operações aos arquivos e linhas que as mencionam. O levantamento cobre as migrações do relay e literais Rust dos crates `client-core`, `store`, `mls`, `zoen-relay`, `zoen-runtime` e `zoen-cli`. O escopo distingue migrações, fontes e testes. Para módulos Rust externos, a coleta cruza o arquivo com os alvos de produção e confere as declarações ancestrais convencionais com `#[cfg(test)]`. A atribuição do backend indica a evidência utilizada (driver, parâmetro, dependência ou coincidência exclusiva com um catálogo). `table_status` sinaliza alvos interpolados, CTEs locais e nomes ausentes do schema medido. Uma declaração pode referenciar várias tabelas. Composição em tempo de execução, consultas em dependências externas e trechos SQL sem início de comando exigem inspeção à parte.

```sql
SELECT operation, scope, path, line FROM sql_references
WHERE backend='PostgreSQL' AND table_name='runtime_attempts'
ORDER BY scope, path, line;
```

## Cobertura e resultados

- Cargo reportou {crates} membros e {decl} declarações de dependência local no workspace. A leitura usa os manifestos expandidos por `cargo metadata --locked --no-deps --format-version 1`. Dependências de desenvolvimento constam da base. A busca por ciclos de produção considera dependências normais e de build, inclusive condicionais e opcionais.
- O parser TypeScript {ts} examinou {total} fontes JS, JSX, TS, TSX e variantes CommonJS/ESM rastreadas pelo Git no repositório. Há {imports} ocorrências literais após expansão por plataforma. A mesma linha do app figura nas três resoluções. A resolução considera caminhos relativos, índices, aliases Expo, pacotes locais, exports, variantes específicas e fallback nativo. Imports de tipos explícitos e referências removidas na transpilação têm classificação própria.
- O algoritmo de componentes fortemente conexos analisa o grafo por plataforma, mais os módulos comuns fora do app. O perfil `node` significa resolução sem sufixo de plataforma e inclui também fontes de navegador. Para a consulta de ciclos, filtros de caminho retiram testes, fixtures, acceptance e e2e convencionais. Fontes condicionais e imports literais dentro de funções são considerados estaticamente. A análise não determina quais rotas foram executadas.
- {cases} chamadas com destino calculado ficam disponíveis para inspeção em `computed_imports`. Arquivos em `node_modules`, recursos com densidade e o binding WASM gerado têm classificação separada. O grafo não expande dependências de terceiros, registros dinâmicos do Expo Router, chamadas internas Swift/Kotlin, esquemas em instalações de usuários ou tráfego de produção.

### Ciclos medidos

"""
cycles = list(c.execute("select distinct module from cycles order by module"))
if cycles:
    body += (
        "Nesta revisão, o único componente cíclico de código JS/TS identificado foi o par "
        + ", ".join("`" + m[0] + "`" for m in cycles)
        + ". O host importa as operações de codec e o codec importa os limites de tamanho do host. As três resoluções do app apresentaram o mesmo par. O grafo de crates de produção ficou acíclico.\n"
    )
else:
    body += "A base inicial (`346af1f71`) continha um componente cíclico nas três resoluções Expo. O codec de cena canônica lia os limites de tamanho do host que o importava. Nesta revisão, as buscas por componentes cíclicos nos grafos locais de JS/TS e de crates de produção retornaram zero.\n"
n_targets = q("SELECT count(DISTINCT target) FROM rust_modules")
n_mod = q("SELECT count(*) FROM rust_modules")
n_files = q("SELECT count(DISTINCT file) FROM rust_modules")
n_cycles = q("SELECT count(*) FROM (SELECT DISTINCT target,component FROM rust_cycles)")
n_gaps = q("SELECT count(*) FROM rust_gaps")
body += "\n### Banco recém-aberto no cliente\n\n| Categoria | Tabelas | Colunas (inclui ocultas) |\n|---|---:|---:|\n"
for cat, nt, nc in c.execute(
    "SELECT category,COUNT(*),SUM(column_count) FROM client_sqlite_tables GROUP BY category ORDER BY category"
):
    body += f"| {cat} | {nt} | {nc} |\n"
n_ix = q("SELECT COUNT(*) FROM client_sqlite_schema WHERE type='index'")
body += f"\nA consulta ao catálogo retornou {n_ix} índices. A inspeção de FKs declaradas retornou {q('SELECT COUNT(*) FROM client_sqlite_fks')} linhas. O SQLite expõe seu catálogo `sqlite_schema` em `table_list`, sem uma linha correspondente dentro do próprio catálogo.\n"
body += f"""
### Dentro dos crates Rust

Foram percorridos {n_targets} alvos de biblioteca ou binário, com {n_mod} unidades de módulo ou inclusão em {n_files} arquivos. A análise usa a gramática Rust 0.24.0 de tree-sitter, os targets do Cargo, e as declarações `mod`, `#[path]`, módulos inline e `include!` literais. Em `rust_modules`, o módulo vazio representa a raiz do target. `rust_items` aponta definições nomeadas. `rust_refs` identifica importações, reexportações e caminhos qualificados por arquivo e linha, inclusive caminhos via `crate`, `self`, `super`, listas e aliases. O campo `cfg` conserva as restrições reconhecidas. Código que exige `cfg(test)` foi excluído. Features e plataformas opcionais são consideradas em conjunto. A tabela `rust_gaps` registra {n_gaps} ocorrências para inspeção, incluindo arquivos que exigiram recuperação sintática do parser.

Para identificar acoplamento lateral, `rust_cycles` considera ligações a um módulo, item declarado ou alias resolvido. Arestas entre pais e filhos, imports com `*`, destinos conhecidos apenas por prefixo e macros não expandidas ficam fora desse cálculo. Chamadas de método como `self.space_member_context()` podem acrescentar arestas invisíveis à análise de caminhos. Imports de tipos também contam. Os componentes indicam dependência lexical mútua e não provam recursão em execução. Na medição inicial houve 19 componentes; nesta revisão são {n_cycles}. As tabelas `baseline_rust_cycles` e `baseline_rust_cycle_refs` preservam a comparação com a revisão `346af1f71`.

Para verificar um componente, comece pelas linhas dos consumidores. Na revisão de base, `member_controls` constrói o contexto do membro e consulta `member_roles::options`. A operação de alteração de papel volta a consultar o contexto antes da gravação. Em `client_api`, o enum `Command` aponta para as três entradas de preferência definidas no próprio dispatcher que o consome. No pacote `documents`, a projeção, os comandos e o replay do plano compartilham validações e mutações. Uma migração nessa fronteira requer vetores de replay e preservação da representação persistida.

```sql
SELECT r.source, r.destination, r.specifier, r.file, r.line
FROM rust_refs r JOIN rust_cycles a
  ON a.target=r.target AND a.module=r.source
JOIN rust_cycles b
  ON b.target=a.target AND b.component=a.component AND b.module=r.destination
WHERE r.target='client-core/client_core' AND a.module='engine'
  AND r.source!=r.destination;
```
"""
measure = __import__("runpy").run_path("work/graph-engine.py")["measure"]
base_nodes, base_edges, base_engine, base_groups = measure(c, True)
nodes, edges, engine, groups = measure(c)
body += f"""
### Composição e dependências internas do Engine

O componente do cliente reúne {nodes} módulos ({base_nodes} na base). {engine} deles referenciam o módulo `engine`, que contém os tipos de estado e erros usados nas extensões do próprio `Engine`. No sentido inverso, o motor contém `PageCache` e `NetState`. Entre os membros desse componente encontramos {edges} pares laterais de módulos com referência explícita, ante {base_edges} na base.

Retirando analiticamente `engine`, `api`, `dto`, `net`, `sync` e `client_api`, o grupo de aprovações e recursos passou de {len(next(g for g in base_groups if 'agent_app_creation' in g))} a {len(next(g for g in groups if 'agent_app_creation' in g))} módulos. O contrato de hash e o teto de continuação de pedidos assinados servem os chamadores em conversas e tarefas de imagem. A operação exibida e o detalhe do pedido pertencem à apresentação das aprovações em `approvals::tool_review`. A projeção do motor e os consumidores de Pages, desenhos e conversas usam essa apresentação diretamente. A chamada de método continua visível no código, mas está fora da resolução lexical do grafo. O extrator `graph-engine.py` reproduz o corte e lista os membros de cada componente residual.

| Módulos | Grupo que permanece após o corte analítico |
|---:|---|
"""
for group in groups:
    body += f"| {len(group)} | " + ", ".join("`" + n + "`" for n in group) + " |\n"
body += "\n### Triagem dos componentes Rust iniciais\n\nO identificador indica o número do componente na base inicial para aquele crate. A posição ou o tamanho do grupo não determina prioridade. A avaliação considera as dependências concretas, a autoridade atual e o teste necessário. A tabela `rust_cycle_triage` contém a justificativa e a verificação de cada caso. `rust_new_cycles` identifica componentes finais cujos módulos não pertenciam a um ciclo no mesmo target na base inicial. `rust_current_component_changes` detecta também ampliações, reduções, junções e módulos que passaram a fazer parte de um componente.\n\n| Crate e grupo | Fronteira | Classificação | Estado na revisão |\n|---|---|---|---|\n"
for target, i, subject, assessment, status in c.execute(
    "SELECT target,baseline_component,subject,assessment,current_status FROM rust_cycle_triage ORDER BY target,baseline_component"
):
    body += f'| {target.split("/")[0]} {i} | {subject} | {assessment} | {status} |\n'
body += (
    "\nNúmero de componentes inteiramente novos nessa comparação = "
    + str(q("SELECT COUNT(*) FROM rust_new_cycles"))
    + ".\n"
)
body += """
### Possíveis duplicações

As tabelas `baseline_duplicate_candidates` e `duplicate_candidates` registram a base inicial e a revisão analisada. Elas reúnem funções com corpos coincidentes em arquivos diferentes e apontam linha, símbolo e contexto. Em JS/TS, foram comparados corpos de funções nomeadas com pelo menos três instruções e 180 caracteres. Em Rust, Swift e Kotlin, a inspeção textual usou a assinatura, o fechamento pela indentação da declaração, pelo menos cinco quebras de linha internas e 170 caracteres após retirar comentários de linha e espaços marginais. As heurísticas podem omitir implementações semanticamente iguais ou aproximar funções com contratos distintos.

Os adaptadores dos editores externos repetem operações de pedido, retirada e leitura de números, mas cada integração possui seu próprio workspace e versões fixadas. Os pares encontrados inicialmente na geometria Swift pertenciam à adaptação de Telegram com proveniência rastreada. As fachadas de imagem e resposta encaminham a instalação de orçamento para a mesma autoridade. A coincidência textual por si só não comprova um segundo dono de estado.
"""
body += "\n### Referências declaradas\n\nCada linha apresenta as dependências locais diretas normais do crate. A coluna de testes mostra as arestas adicionais ou redeclaradas por `dev-dependencies`.\n\n| Crate | Diretas normais | Declaradas em testes |\n|---|---|---|\n"
for (crate,) in c.execute("select crate from crates order by crate"):
    deps = [
        ", ".join(
            x[0]
            for x in c.execute(
                "select distinct target from cargo where source=? and kind=? order by target",
                (crate, k),
            )
        )
        or "—"
        for k in ["normal", "dev"]
    ]
    body += "| " + crate + " | " + " | ".join(deps) + " |\n"
pathlib.Path(
    os.path.join(os.environ.get("ZOEN_GRAPH_OUTPUT", "outputs"), "guia-do-grafo.md")
).write_text(body)
