"""Write a synthetic profile for screenshots and interface tests. No real data.

python packaging/demo_home.py FOLDER [--lang pt|en] [--scale 1.0]
"""
import argparse
import json
import os
from pathlib import Path
import time
import uuid

parser = argparse.ArgumentParser()
parser.add_argument("folder", type=Path)
parser.add_argument("--lang", choices=["pt", "en"], default="en")
parser.add_argument("--scale", type=float, default=1.0)
args = parser.parse_args()
home = args.folder.resolve()
home.mkdir(parents=True, exist_ok=False)
windows = os.name == "nt"
config = home / ("AppData/Roaming" if windows else ".config")
data = home / ("AppData/Local" if windows else ".local/share")
cache = home / ("AppData/Local" if windows else ".cache")
now = time.time()
MB = 1024 * 1024
seq = iter(range(1, 10_000))


def ident():
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"agentsweep-demo-{next(seq)}"))


def put(path, days, size=0, text=""):
    """A sparse file: it reports its size without using the disk."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, "utf-8", newline="\n")
    size = int(size * MB * args.scale)
    if size > len(text):
        os.truncate(path, size)
    at = now - days * 86400 - 7200
    os.utime(path, (at, at))
    return path


def slug(path):
    return "".join(c if c.isascii() and c.isalnum() else "-" for c in str(path))


def t(pt, en):
    return pt if args.lang == "pt" else en


shop = home / "dev" / t("loja-virtual", "storefront")
api = home / "dev" / t("api-fiscal", "billing-api")
app = home / "dev" / t("app-entregas", "delivery-app")
site = home / "dev" / "portfolio"
old = home / "dev" / t("prototipo-chat", "chat-prototype")
for p in (shop, api, app, site):
    (p / ".git").mkdir(parents=True)


def claude(project, task, days, size, undo=0.0):
    s = ident()
    line = json.dumps({"type": "user", "cwd": str(project), "sessionId": s,
                       "message": {"role": "user", "content": task}}) + "\n"
    put(home / ".claude/projects" / slug(project) / f"{s}.jsonl", days, size, line)
    if undo:
        put(home / ".claude/file-history" / s / "a1@v2", days, undo)


def codex(project, task, days, size):
    s = ident()
    day = time.strftime("%Y/%m/%d", time.gmtime(now - days * 86400))
    lines = [{"type": "session_meta", "payload": {"id": s, "cwd": str(project)}},
             {"type": "event_msg", "payload": {"type": "user_message", "message": task}}]
    text = "".join(json.dumps(x) + "\n" for x in lines)
    stamp = time.strftime("%Y-%m-%dT%H-%M-%S", time.gmtime(now - days * 86400))
    put(home / ".codex/sessions" / day / f"rollout-{stamp}-{s}.jsonl", days, size, text)


claude(shop, t("Corrigir o login com Google no checkout", "Fix Google sign-in at checkout"), 4, 38, 22)
claude(shop, t("Migrar o carrinho para o novo banco", "Move the cart to the new database"), 37, 121, 64)
claude(shop, t("Deixar as imagens do catálogo mais leves", "Make catalog images lighter"), 96, 84, 12)
codex(shop, t("Escrever testes do cálculo de frete", "Write tests for shipping costs"), 21, 57)
codex(shop, t("Trocar o provedor de pagamento", "Switch the payment provider"), 143, 73)
claude(api, t("Gerar nota fiscal em lote", "Issue invoices in batches"), 9, 66, 18)
claude(api, t("Descobrir por que o relatório mensal trava", "Find out why the monthly report hangs"), 118, 142, 31)
codex(api, t("Atualizar as rotas para a versão 2", "Update the routes to version 2"), 64, 49)
claude(app, t("Desenhar a tela de rastreio", "Design the tracking screen"), 2, 27)
claude(app, t("Notificações quando a entrega atrasa", "Notify when a delivery is late"), 51, 35, 9)
claude(site, t("Refazer a página inicial", "Rebuild the home page"), 71, 19)
claude(old, t("Primeira versão do chat com IA", "First version of the AI chat"), 226, 208, 97)
codex(old, t("Guardar o histórico de mensagens", "Store the message history"), 231, 91)

registry = {str(shop): "shop", str(app): "app"}
put(home / ".gemini/projects.json", 3, 0, json.dumps({"projects": registry}))
put(home / ".gemini/history/shop/objects/pack/p1.pack", 82, 312)
put(home / ".gemini/tmp/app/chats/session-2026-10-02T10-00-ab12cd34.jsonl", 88, 14,
    json.dumps({"type": "user", "content": t("Resumir os logs de entrega", "Summarize the delivery logs")}) + "\n")
put(home / ".gemini/tmp/bin/rg", 40, 6)

tree = home / ".codex/worktrees/7f3a" / api.name
admin = api / ".git/worktrees" / api.name
put(admin / "HEAD", 30, 0, "ref: refs/heads/" + t("rotas-v2", "routes-v2") + "\n")
put(tree / ".git", 30, 0, f"gitdir: {admin}\n")
put(tree / "node_modules/bundle.bin", 30, 418)

for i in range(48):
    put(home / ".claude/todos" / f"{ident()}-agent-x.json", 60 + i, 0.02)
put(home / ".claude/file-history" / ident() / "b@v1", 90, 44)
put(home / ".claude/shell-snapshots/snapshot-bash-1.sh", 12, 1)
put(home / ".codex/log/codex-tui.log", 1, 86)
put(home / ".codex/cache/plugins.bin", 6, 58)
versions = home / ".local/share/claude/versions" if not windows else data / "claude/versions"
for v, d in (("2.1.349", 24), ("2.1.355", 11), ("2.1.358", 1)):
    put(versions / v, d, 214)
put(cache / "opencode/packages/node_modules.bin", 33, 164)
put(config / "Cursor/Cache/data_1", 5, 236)
put(config / "Cursor/CachedData/a/code.bin", 5, 121)
put(config / "Cursor/logs/main.log", 5, 17)
uri = "file://" + ("/" if windows else "") + str(old).replace("\\", "/")
put(config / "Cursor/User/workspaceStorage/w1/workspace.json", 190, 0, json.dumps({"folder": uri}))
put(config / "Cursor/User/workspaceStorage/w1/state.vscdb", 190, 72)
put(cache / "ms-playwright/mcp-chrome-5f1c/Default/Cache.bin", 45, 133)
put(app / ".aider.tags.cache.v4/cache.db", 77, 11)
print(home)
