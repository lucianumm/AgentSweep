# What AgentSweep finds

[Português](#o-que-o-agentsweep-encontra)

AgentSweep goes straight to the folders each agent uses, then to the projects those agents worked on. Each row below is one kind of item in the list.

| Agent | Conversations | Also finds | Project and task |
| --- | --- | --- | --- |
| Claude Code | One item per session, with its undo copies, debug log, task lists, attachments and temporary files | Leftovers of deleted sessions, worktrees, plans, MCP logs, caches, old versions | Yes |
| Codex | Sessions and archived sessions, with images and shell snapshots | Worktrees, logs, caches, old standalone versions | Yes |
| Gemini CLI | Chats with their tool output | Checkpoints, plans, logs, helper programs | Yes |
| Antigravity | Conversations with their plans | Browser recordings, editor caches and logs | Task only |
| Qwen Code | Chats with their debug log | Checkpoints, tool output, worktrees | Yes |
| OpenCode | Sessions stored as JSON | Snapshots, worktrees, logs, caches | Yes |
| GitHub Copilot | CLI sessions and VS Code chats | Logs, old CLI versions, search caches | Yes |
| Cursor | Agent transcripts and CLI chats | Worktrees, terminals, caches, logs, old versions | Yes |
| Windsurf, Trae, Kiro | Windsurf conversations | Editor caches and logs, state of deleted projects | Editor state only |
| Cline, Roo Code, Kilo Code | One item per task | Checkpoints and caches | Yes |
| Continue | Sessions | Search index, autocomplete cache, logs, browser snapshots | Yes |
| Aider | Chat history kept in the project | Repository map cache | Project only |
| Goose, Amp, Droid, Kimi, Pi | Sessions | Logs, where the agent keeps them | Yes |
| Zed, Crush | Crush conversations kept in the project | Logs and program copies | Project only |
| Playwright MCP | None | Browser profiles | No |

`agentsweep agents` lists the ones found on your computer. Moved folders are followed through the variables of each agent, such as `CLAUDE_CONFIG_DIR` and `CODEX_HOME`.

## The three levels

| Level | Meaning | Kinds |
| --- | --- | --- |
| Safe to clean | The agent creates it again or no longer reads it | cache, index, log, temporary, old_version, leftovers of deleted conversations |
| History | You lose the ability to reopen something | conversation, checkpoint, attachment, plan, workspace, backup, browser |
| Contains code | May hold work that exists nowhere else | worktree |

## What it never lists

Credentials, settings, memory, rules, skills, plugins, custom agents, prompt history, shared databases and source files.

Conversations that an agent keeps inside a shared database cannot be cleaned one by one: current OpenCode and Goose sessions, Cursor chats in the editor and Zed threads. AgentSweep leaves those databases alone. Delete these conversations in the agent.

## How the locations were confirmed

- **Against the source code or the official documentation of the agent:** Claude Code, Codex, Gemini CLI, Qwen Code, OpenCode, Cline, Roo Code, Continue, Aider, Goose, Kimi, Pi and Zed.
- **From known layouts, without a source to check:** GitHub Copilot CLI, Cursor, Windsurf, Antigravity, Trae, Kiro, Kilo Code, Amp, Droid, Crush and Playwright MCP. A layout that changed makes items disappear from the list.

Automated tests build a synthetic profile and check that the items appear, that the private files listed above do not, and that everything can be restored.

---

# O que o AgentSweep encontra

O AgentSweep vai direto às pastas de cada agente e, depois, aos projetos em que eles trabalharam. A tabela acima mostra o que aparece na lista para cada um. O comando `agentsweep agents` mostra quais existem no seu computador.

## Os três níveis

| Nível | O que significa | Tipos |
| --- | --- | --- |
| Pode limpar | O agente recria ou não lê mais | cache, índice, log, temporário, versão antiga, sobras de conversas apagadas |
| Histórico | Você deixa de poder reabrir algo | conversa, ponto de restauração, anexo, plano, estado do editor, cópia antiga, navegador |
| Contém código | Pode guardar trabalho que só existe ali | cópia de trabalho do Git |

## O que nunca aparece

Credenciais, configurações, memórias, regras, skills, plugins, agentes personalizados, histórico de prompts, bancos de dados compartilhados e código-fonte.

Conversas guardadas dentro de um banco compartilhado não podem ser limpas uma a uma: sessões atuais do OpenCode e do Goose, conversas do editor Cursor e do Zed. O AgentSweep não mexe nesses bancos. Apague essas conversas no próprio agente.

## Como os locais foram confirmados

- **No código-fonte ou na documentação oficial do agente:** Claude Code, Codex, Gemini CLI, Qwen Code, OpenCode, Cline, Roo Code, Continue, Aider, Goose, Kimi, Pi e Zed.
- **Por estruturas conhecidas, sem fonte para conferir:** GitHub Copilot CLI, Cursor, Windsurf, Antigravity, Trae, Kiro, Kilo Code, Amp, Droid, Crush e Playwright MCP. Se a estrutura mudou, os itens deixam de aparecer na lista.
