# الأسطح والتكاملات

[العربية](#العربية) · [English](#english)

## العربية

أسطح Lutea تستدعي الشيفرة المشتركة نفسها (`crates/lutea-surface`، [ADR-0014](../docs/adr/0014-gateway-surfaces.md))، فتعطي الجواب نفسه. وحزمة المطابقة (953 حالة) تقارن أجوبة النواة وwasm32 وMCP وPython بايتًا ببايت:

```bash
bash scripts/conformance.sh
```

يحتاج Python فيه `oracle/requirements.txt` (يُسمّى في `PYTHON`)، وNode، وبيئة maturin في `.venv-py`. وبلا هذه البيئة تُتخطّى مقارنة Python ويقول السكربت ذلك.

| السطح | ما هو | دليله |
|---|---|---|
| سطر الأوامر | `lutea validate` و`plan` و`measure` و`check` و`repair` و`verify` | [cli.md](../docs/guide/ar/cli.md) |
| خادم MCP | `lutea mcp`، بأدوات الأوامر الستة نفسها | [mcp.md](../docs/guide/ar/mcp.md) |
| Python | `validate` و`plan` و`check` و`verify` و`measure_text` و`truncate` | [python.md](../docs/guide/ar/python.md) |
| `@lutea/core` | النواة لـJavaScript (wasm32) | [npm-core.md](../docs/guide/ar/npm-core.md) |
| **مهارة الوكيل** | تعلّم الوكيل الحلقة: خطّط ← ابنِ ← قِس ← افحص ← أصلِح ← تحقّق | [`agent-skill/lutea/SKILL.md`](agent-skill/lutea/SKILL.md) |

### مهارة الوكيل

ملف تعليمات بالإنجليزية يقرؤه الوكيل: متى يستعمل Lutea، وكيف يقرأ الحالات الثلاث، وما الذي لا يجوز له أن يدّعيه، وما التجريبي. وللوكيل الذي يقرأ المهارات من مجلد، انسخ المجلد `agent-skill/lutea/` إلى مجلد مهاراته، ثم اربط [خادم MCP](../docs/guide/ar/mcp.md#الإعداد) أو ضع `lutea` في `PATH`.

---

## English

Lutea's surfaces call the same shared code (`crates/lutea-surface`, [ADR-0014](../docs/adr/0014-gateway-surfaces.md)), so they give the same answer. The conformance suite (953 cases) compares the answers of the core, wasm32, MCP and Python byte for byte:

```bash
bash scripts/conformance.sh
```

It needs a Python with `oracle/requirements.txt` (named in `PYTHON`), Node, and a maturin environment in `.venv-py`. Without that environment the Python comparison is skipped, and the script says so.

| Surface | What it is | Guide |
|---|---|---|
| Command line | `lutea validate`, `plan`, `measure`, `check`, `repair`, `verify` | [cli.md](../docs/guide/en/cli.md) |
| MCP server | `lutea mcp`, with the same six verbs as tools | [mcp.md](../docs/guide/en/mcp.md) |
| Python | `validate`, `plan`, `check`, `verify`, `measure_text`, `truncate` | [python.md](../docs/guide/en/python.md) |
| `@lutea/core` | The core for JavaScript (wasm32) | [npm-core.md](../docs/guide/en/npm-core.md) |
| **Agent skill** | Teaches an agent the loop: plan → build → measure → check → repair → verify | [`agent-skill/lutea/SKILL.md`](agent-skill/lutea/SKILL.md) |

### The agent skill

An instruction file for the agent: when to use Lutea, how to read the three outcomes, what it must not claim, and what is experimental. For an agent that loads skills from a directory, copy `agent-skill/lutea/` into its skills directory, then connect the [MCP server](../docs/guide/en/mcp.md#setup) or put `lutea` on its `PATH`.
