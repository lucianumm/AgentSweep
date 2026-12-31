# Command line

[Português](#linha-de-comando)

The commands and JSON fields are the same in both languages. `--lang pt` or `--lang en` changes the text. `--json` works with every command except `mcp`.

| Command | What it does |
| --- | --- |
| `agentsweep` | Scans and shows the largest projects |
| `agentsweep scan` | The same, with filters |
| `agentsweep show ID` | Explains one item and lists its paths |
| `agentsweep clean` | Moves items to quarantine, by ID or filter |
| `agentsweep quarantine` | Lists the quarantine |
| `agentsweep restore ID` | Puts items back. `--all` for everything |
| `agentsweep purge ID` | Deletes quarantined items for good. `--all`, `--held-for DAYS` |
| `agentsweep agents` | Lists supported agents and the space each one uses |
| `agentsweep mcp` | Serves [agents over MCP](MCP.md) |

## Filters

`scan` and `clean` take the same filters. They combine.

| Option | Chooses |
| --- | --- |
| `--safe` | Only what can be cleaned without losing anything |
| `--level safe\|history\|work` | One level |
| `--project NAME` | A project, by name or part of its path |
| `--agent NAME` | One agent, such as `claude-code` |
| `--kind KIND` | One kind, such as `conversation`, `cache`, `log`, `worktree` |
| `--older-than DAYS` | What has not changed for this long |
| `--deleted-projects` | What belonged to projects that no longer exist |

`--search FOLDER` also looks in a folder for projects and other profiles. `--everywhere` does it on every local drive. These take longer.

## Examples

```bash
agentsweep clean --safe
```

```bash
agentsweep scan --project storefront --all
```

```bash
agentsweep clean --kind conversation --older-than 90 --deleted-projects
```

```bash
agentsweep purge --held-for 30 --yes
```

`clean` and `purge` show the list and ask first. `--yes` skips the question, which a script needs. Worktrees are left out unless you name them or use `--kind worktree`.

## Exit codes

`0` done, `2` wrong arguments or nothing found, `4` not confirmed, `5` something stayed in place, `6` other failure. With `--json`, failures go to stderr as `{"error", "message"}`.

## Variables

`AGENTSWEEP_DATA` changes where the quarantine and settings live. `AGENTSWEEP_HOME` scans another folder as if it were your profile.

---

# Linha de comando

Os comandos e os campos JSON são iguais nos dois idiomas. Use `--lang pt` ou `--lang en` para trocar os textos. `--json` funciona em todos os comandos, exceto `mcp`.

| Comando | O que faz |
| --- | --- |
| `agentsweep` | Analisa e mostra os maiores projetos |
| `agentsweep scan` | O mesmo, com filtros |
| `agentsweep show ID` | Explica um item e lista os caminhos |
| `agentsweep clean` | Move itens para a quarentena, por ID ou filtro |
| `agentsweep quarantine` | Lista a quarentena |
| `agentsweep restore ID` | Devolve itens. `--all` para todos |
| `agentsweep purge ID` | Apaga itens da quarentena para sempre. `--all`, `--held-for DIAS` |
| `agentsweep agents` | Lista os agentes compatíveis e o espaço de cada um |
| `agentsweep mcp` | Atende [agentes por MCP](MCP.md) |

Os filtros da tabela acima valem para `scan` e `clean` e podem ser combinados. `--search PASTA` procura também projetos e outros perfis em uma pasta. `--everywhere` faz isso em todos os discos locais e demora mais.

`clean` e `purge` mostram a lista e perguntam antes. `--yes` pula a pergunta. Cópias de trabalho do Git só entram pelo ID ou com `--kind worktree`.
