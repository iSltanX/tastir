# أمثلة تسطير

[العربية](#العربية) · [English](#english)

## العربية

ثلاثة أمثلة قصيرة تستعمل تسطير (Tastir) من حزمه، كما تستعمله في مشروعك. وبجانب كل مثال مخرجه كما طُبع.

| المثال | ما يُظهره | شغّله | مخرجه |
|---|---|---|---|
| [`check-arabic-page/`](check-arabic-page/) | قياس صفحة عربية وفحصها بعقد، بسطر الأوامر وNode وPython. في الصفحة ثلاث شارات: واحدة تخالف، وواحدة تطابق، وواحدة يمتنع تسطير عن الحكم عليها | `bash check.sh`، أو `node check.mjs`، أو `python check.py` | [`output.cli.txt`](check-arabic-page/output.cli.txt) و[`output.txt`](check-arabic-page/output.txt) |
| [`plan-bilingual-page/`](plan-bilingual-page/) | تخطيط عقد من مواصفات صفحة بالعربية والإنجليزية، ثم قياس صفحة بُنيت بقيمه وفحصها | `bash plan.sh` | [`output.txt`](plan-bilingual-page/output.txt) |
| [`mcp-agent/`](mcp-agent/) | وكيل يقيس صفحة ويفحصها ويصلحها ثم يعيد الفحص، عبر خادم MCP | `node agent.mjs` | [`output.txt`](mcp-agent/output.txt) |

وبقية المجلدات (`intent/` و`planned/` و`profiles/` و`research/` وغيرها) عيّنات لصيغ البيانات تستعملها الاختبارات.

### ما تحتاجه

- Node 24.16 أو أحدث، وChromium headless shell بناء 1255.
- Python 3.10 أو أحدث، لمثال Python.

### التثبيت

الإصدار 0.1.0 منشور على npm وPyPI وcrates.io. ثبّت سطر الأوامر أولًا: `cargo install tastir-cli --locked`، أو [الملف التنفيذي من صفحة الإصدار](../docs/guide/ar/README.md#الملف-التنفيذي-من-صفحة-الإصدار). ثم انسخ المستودع، وضع الأمثلة وخطوطها في مجلد مستقل تثبّت فيه بقية الحزم:

```bash
git clone https://github.com/iSltanX/tastir
mkdir -p tastir-examples/conformance
cp -R tastir/examples tastir-examples/
cp -R tastir/conformance/fonts tastir-examples/conformance/
cd tastir-examples
npm init -y
npm install @tastir/core @tastir/probe
npx playwright-core install chromium-headless-shell
python3 -m venv .venv
. .venv/bin/activate
pip install tastir
```

ثم ادخل مجلد المثال وشغّله:

```bash
cd examples/check-arabic-page
```

```bash
node check.mjs
```

```text
1 violation, 1 pass, 1 abstain
violation #new      1.91px from centre
pass      #delivery 0.29px from centre
abstain   #paid     not-applicable
```

وصفحات الأمثلة تحمّل خطوطها من `conformance/fonts/`. فإن نقلت مثالًا إلى مكان آخر، فغيّر مسار الخط في صفحته.

### وصل وكيلك بخادم MCP

`agent.mjs` يؤدي دور الوكيل بنفسه ليظهر ما يُرسل وما يعود. أما وكيلك فيتصل بالخادم من إعداده:

```json
{
  "mcpServers": {
    "tastir": {
      "command": "/path/to/bin/tastir",
      "args": ["mcp"],
      "env": { "TASTIR_PROBE": "/path/to/project/node_modules/@tastir/probe/dist/cli.js" }
    }
  }
}
```

والتفصيل في [دليل MCP](../docs/guide/ar/mcp.md).

### للمساهم

```bash
bash scripts/package.sh
bash scripts/examples.sh
```

الأول يبني الحزم من المستودع، والثاني يثبّت الحزم المبنية في مشروع مؤقت خارج المستودع، ويشغّل الأمثلة كلها، ويفشل إن تغيّر مخرج أحدها. وبعد تغيير مقصود: `bash scripts/examples.sh --update`.

---

## English

Three short examples that use Tastir from its packages, the way you would in your own project. Each one comes with the output it printed.

| Example | What it shows | Run | Output |
|---|---|---|---|
| [`check-arabic-page/`](check-arabic-page/) | Measure an Arabic page and check it against a contract, with the command line, Node and Python. The page has three badges: one violates the rule, one passes, and one Tastir abstains on | `bash check.sh`, `node check.mjs` or `python check.py` | [`output.cli.txt`](check-arabic-page/output.cli.txt), [`output.txt`](check-arabic-page/output.txt) |
| [`plan-bilingual-page/`](plan-bilingual-page/) | Plan a contract from the intent of an Arabic and English page, then measure and check a page built with its values | `bash plan.sh` | [`output.txt`](plan-bilingual-page/output.txt) |
| [`mcp-agent/`](mcp-agent/) | An agent measures a page, checks it, repairs it and checks again, over the MCP server | `node agent.mjs` | [`output.txt`](mcp-agent/output.txt) |

The other folders (`intent/`, `planned/`, `profiles/`, `research/` and so on) are samples of the data formats, used by the tests.

### You need

- Node 24.16 or later, and Chromium headless shell build 1255.
- Python 3.10 or later, for the Python example.

### Install

Version 0.1.0 is on npm, PyPI and crates.io. Install the command line first: `cargo install tastir-cli --locked`, or [the binary from the release page](../docs/guide/en/README.md#the-binary-from-the-release-page). Then clone the repository, and put the examples and their fonts in a folder of their own, where you install the other packages:

```bash
git clone https://github.com/iSltanX/tastir
mkdir -p tastir-examples/conformance
cp -R tastir/examples tastir-examples/
cp -R tastir/conformance/fonts tastir-examples/conformance/
cd tastir-examples
npm init -y
npm install @tastir/core @tastir/probe
npx playwright-core install chromium-headless-shell
python3 -m venv .venv
. .venv/bin/activate
pip install tastir
```

Then go into an example and run it:

```bash
cd examples/check-arabic-page
```

```bash
node check.mjs
```

```text
1 violation, 1 pass, 1 abstain
violation #new      1.91px from centre
pass      #delivery 0.29px from centre
abstain   #paid     not-applicable
```

The example pages load their fonts from `conformance/fonts/`. If you move an example elsewhere, change the font path in its page.

### Connect your agent to the MCP server

`agent.mjs` plays the agent's part itself, to show what is sent and what comes back. Your own agent connects to the server from its configuration:

```json
{
  "mcpServers": {
    "tastir": {
      "command": "/path/to/bin/tastir",
      "args": ["mcp"],
      "env": { "TASTIR_PROBE": "/path/to/project/node_modules/@tastir/probe/dist/cli.js" }
    }
  }
}
```

See the [MCP guide](../docs/guide/en/mcp.md).

### For contributors

```bash
bash scripts/package.sh
bash scripts/examples.sh
```

The first builds the packages from the repository. The second installs the built packages into a temporary project outside the repository, runs every example, and fails if any output changed. After an intended change: `bash scripts/examples.sh --update`.
