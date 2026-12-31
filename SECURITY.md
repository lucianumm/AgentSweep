# Security policy · Política de segurança

[English](#private-reporting) · [Português do Brasil](#relato-privado)

## Private reporting

Send security reports to [Lucianum](mailto:contato@lumenaxis.dev.br?subject=AgentSweep%20security) at **contato@lumenaxis.dev.br** with the subject **AgentSweep security**. Use email for a potential data loss, an unexpected transfer, exposure of private information or a way to bypass file protection. Keep details out of issues and pull requests.

The maintained versions are the latest [release](https://github.com/lucianumm/AgentSweep/releases/latest) and `main`. Include the version or commit, the system, the command or screen, what you expected and the impact. Use a small example with synthetic data. Leave out credentials, user names, real paths, conversations and quarantined files.

### Quarantine and recovery

- The quarantine is in `%LOCALAPPDATA%\AgentSweep\v3` on Windows and `~/.local/share/agentsweep` on Linux. Keep that folder whole. Removing the program leaves it in place.
- If a move was interrupted, open AgentSweep again. A move that did not finish is undone. A restore or a deletion that did not finish is completed.
- If a new file took the original path, **Restore** stops and keeps both. Move the new one away and restore again.
- Deleting from the quarantine cannot be undone.
- Only your user can open the folder. AgentSweep adds no encryption, so programs running as you, or as administrator, can read it.

### Agents over MCP

An agent connected to `agentsweep mcp` can move items to quarantine and restore them, always inside the list the scan produced. It cannot name arbitrary paths, and no tool deletes for good. Titles of old conversations reach the agent and could contain instructions written by someone else. The server marks them as data, and `--no-titles` removes them.

## Relato privado

Envie o relato para [Lucianum](mailto:contato@lumenaxis.dev.br?subject=AgentSweep%20security) em **contato@lumenaxis.dev.br** com o assunto **AgentSweep security**. Use o e-mail se houver risco de perda de dados, movimentação inesperada, exposição de informações privadas ou falha nas proteções dos arquivos. Não publique os detalhes em issues ou pull requests.

A manutenção cobre a [versão mais recente](https://github.com/lucianumm/AgentSweep/releases/latest) e a branch `main`. Informe a versão ou o commit, o sistema, o comando ou a tela, o que você esperava e o impacto. Use um exemplo mínimo com dados fictícios. Omita credenciais, nomes de usuário, caminhos reais, conversas e arquivos da quarentena.

### Quarentena e recuperação

- A quarentena fica em `%LOCALAPPDATA%\AgentSweep\v3` no Windows e em `~/.local/share/agentsweep` no Linux. Preserve a pasta inteira. Remover o programa não a apaga.
- Se uma movimentação foi interrompida, abra o AgentSweep de novo. Uma movimentação incompleta é desfeita. Uma restauração ou exclusão incompleta é concluída.
- Se outro arquivo ocupou o caminho original, **Restaurar** para e mantém os dois. Mova o novo e restaure outra vez.
- Apagar da quarentena não pode ser desfeito.
- Só o seu usuário abre a pasta. O AgentSweep não adiciona criptografia, então programas executados por você ou pelo administrador conseguem ler o conteúdo.

### Agentes por MCP

Um agente conectado ao `agentsweep mcp` pode mover itens para a quarentena e restaurar, sempre dentro da lista encontrada pela análise. Ele não pode indicar caminhos livres, e nenhuma ferramenta apaga para sempre. Títulos de conversas antigas chegam ao agente e podem conter instruções escritas por outra pessoa. O servidor os marca como dados, e `--no-titles` os remove.
