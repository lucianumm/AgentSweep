# AgentSweep for agents (MCP)

[Português](#agentsweep-para-agentes-mcp)

`agentsweep mcp` is a local MCP server over standard input and output. An agent can find residue, plan a cleanup, move it to quarantine and restore it. **No tool deletes anything for good.** That stays with you, in the app or with `agentsweep purge`.

## Connect

`agentsweep mcp --setup` prints the exact command or settings for each client, with the path of your installation. The app shows the same under **Connect an agent**. AgentSweep does not edit your settings.

```bash
claude mcp add --scope user agentsweep -- agentsweep mcp
```

```bash
codex mcp add agentsweep -- agentsweep mcp
```

For a client that reads JSON:

```json
{
  "mcpServers": {
    "agentsweep": { "command": "agentsweep", "args": ["mcp"] }
  }
}
```

On Windows, use the full path of `cli\agentsweep.exe`.

Then ask, for example: *“Use AgentSweep to see what is left from projects I deleted, and show me a plan before cleaning.”*

## Tools

| Tool | What it does | Changes files |
| --- | --- | --- |
| `scan` | Lists items with size, age, project, task and use. Filters by project, agent, kind, level, age and deleted projects | No |
| `explain` | Says what one item is, what cleaning it means and every path in it | No |
| `plan_cleanup` | Chooses items by ID or filter and returns a plan to show you | No |
| `apply_cleanup` | Moves the items of a plan to quarantine | Moves |
| `quarantine` | Lists quarantined items | No |
| `restore` | Puts items back. Never replaces an existing file | Moves |

## Limits

- Filters choose only the safe level. Conversations and other history need `include_history`, and worktrees need their ID.
- A plan lasts 15 minutes and works once, in the same connection.
- Items that changed or came into use after the plan stay in place.
- A worktree moves only when Git confirms that nothing in it would be lost.
- The quarantine shows which items an agent moved.
- Your client decides whether to ask you before each tool. Keep that prompt on for `apply_cleanup` and `restore`.

## Privacy

The server uses no network. What it returns, including conversation titles and project paths, goes to the agent you connected and to its model provider. Use `agentsweep mcp --no-titles` to leave the titles out. Titles come from old conversations, so the server tells agents to treat them as data.

---

# AgentSweep para agentes (MCP)

`agentsweep mcp` é um servidor MCP local. Um agente pode encontrar resíduos, planejar a limpeza, mover para a quarentena e restaurar. **Nenhuma ferramenta apaga nada para sempre.** Isso fica com você, no aplicativo ou com `agentsweep purge`.

**Conectar.** `agentsweep mcp --setup` mostra o comando ou a configuração de cada cliente, já com o caminho da sua instalação. O aplicativo mostra o mesmo em **Conectar agente**. O AgentSweep não altera as suas configurações. No Windows, use o caminho completo de `cli\agentsweep.exe`.

Depois, peça, por exemplo: *“Use o AgentSweep para ver o que sobrou de projetos que apaguei e me mostre um plano antes de limpar.”*

**Limites.**

- Os filtros escolhem só o que é seguro. Conversas exigem `include_history`, e cópias de trabalho do Git exigem o ID.
- Um plano vale por 15 minutos e uma única vez, na mesma conexão.
- Itens que mudaram ou entraram em uso depois do plano ficam no lugar.
- A quarentena mostra quais itens foram movidos por um agente.
- O seu cliente decide se pergunta antes de cada ferramenta. Mantenha essa pergunta ligada em `apply_cleanup` e `restore`.

**Privacidade.** O servidor não usa a rede. O que ele devolve, incluindo títulos de conversas e caminhos de projetos, chega ao agente conectado e ao provedor do modelo. Use `agentsweep mcp --no-titles` para omitir os títulos.
