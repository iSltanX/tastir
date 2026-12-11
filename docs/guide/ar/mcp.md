# خادم MCP: `tastir mcp`

[English](../en/mcp.md) · العربية · [فهرس الدليل](README.md)

خادم [Model Context Protocol](https://modelcontextprotocol.io) على الدخل والخرج القياسيين، يتيح للوكيل أوامر تسطير (Tastir) أدواتٍ يستدعيها.

## الإعداد

في إعداد عميل MCP، بمسارين مطلقين. ومسار الملف التنفيذي يطبعه `command -v tastir`:

```json
{
  "mcpServers": {
    "tastir": {
      "command": "/path/to/bin/tastir",
      "args": ["mcp"],
      "env": {"TASTIR_PROBE": "/path/to/project/node_modules/@tastir/probe/dist/cli.js"}
    }
  }
}
```

- `validate` و`plan` و`check` و`verify` لا تحتاج غير الملف التنفيذي.
- `measure` و`repair` تشغّلان [المسبار](probe.md)، فتحتاجان Node وChromium، والمسبار حيث يجده الملف التنفيذي ([أين يبحث عنه](cli.md#measure)). ومجلد عمل الخادم يختاره عميل MCP، فسمِّ المسبار في `TASTIR_PROBE` كما في المثال، إلا إن كان الأمر `tastir-probe` على `PATH` الخادم.
- المسارات النسبية تُقرأ من مجلد عمل الخادم، فالمطلقة أسلم. **إلا موضعين** لا يقبلان إلا مسارًا نسبيًّا داخل مجلد عمل الخادم، بلا `..`: `contract_out`، وخطوط مواصفات التصميم حين تُعطى المواصفات كائنًا في `intent`.

وللوكيل الذي يقرأ المهارات: [مهارة تسطير](../../../integrations/agent-skill/tastir/SKILL.md).

## الأدوات

| الأداة | ما تفعله | مدخلاتها الأساسية | تكتب ملفات؟ |
|---|---|---|---|
| `validate` | تتحقق من صحة مستند: بيانات مشهد، أو عقد، أو نتائج، أو مواصفات تصميم، أو ملف مجال، أو تقرير تخطيط | `document` أو `path` | لا |
| `plan` | تخطّط عقدًا من مواصفات التصميم | `intent` أو `intent_path`، و`profile` أو `profile_path` | `contract_out` إن طُلب |
| `check` | تفحص بيانات مشهد بعقد | `scene` أو `scene_path`، و`contract` أو `contract_path`. و`format: "sarif"` اختياري | لا |
| `measure` | تقيس صفحة | `page` أو `fragment`. و`out` يحفظ ملف المشهد كاملًا | `out` و`screenshot` إن طُلبا |
| `repair` | تعدّل نسخة من صفحة وتعيد قياسها | `page`، ومعها `edits` أو `centers` أو `request` | نعم: النسخة المعدَّلة |
| `verify` | تقارن بيانات مشهدين | `before` أو `before_path`، و`after` أو `after_path` | لا |

ولا تقبل الأداة إلا المعطيات التي يعرّفها مخططها: والمعطى غير المعروف خطأ، لا يُتجاهل. وتفاصيل المعطيات في `tools/list`.

**`repair` لا تكتب فوق صفحة المستخدم** إلا بـ`in_place: true`، وبعد قبول التعديل وحده. والتعديل المرفوض تبقى نسخته في `out` (وافتراضيًّا `<page>.repaired.html`) لتعاينها.

**القدرات التجريبية موسومة في أوصاف الأدوات** `plan` و`check` و`repair`، ليقرأها الوكيل قبل أن يعتمد عليها.

## مثال

رسالة في كل سطر. هذا استدعاء `check` على ملف المشهد ذي الانحرافات الثلاثة، بسقف 3000 بايت:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"demo","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check","arguments":{"scene_path":"examples/research/drift.scene.json","contract_path":"examples/research/template.contract.json","max_bytes":3000}}}
```

ويعود الجواب نتيجةَ أداة، نصُّها هو المستند. وهذا النص مختصرًا:

```json
{
  "format": "tastir.truncated/0.1",
  "budget": {
    "complete": false,
    "full_bytes": 20456,
    "max_bytes": 3000,
    "omitted": [
      {"path": "/findings", "total": 20, "kept": 1, "omitted": 19,
       "omitted_by_class": {"pass": 17, "violation": 2}}
    ]
  },
  "document": {"…": "…", "summary": {"violation": 3, "pass": 17, "abstain": 0}}
}
```

الخلاصة تعدّ النتائج كلها، و`omitted` يذكر ما حُذف. [تفاصيل سقف الحجم](outputs.md#سقف-الحجم---max-bytes). والسقف الافتراضي في MCP **32768 بايتًا**، و`max_bytes: 0` يعيد المستند كاملًا.

## المهلة

لكل استدعاء أداة مهلة: **120 ثانية** افتراضيًّا، وتغيّرها بـ`--timeout`، والصفر يلغيها:

```json
{"command": "/path/to/bin/tastir", "args": ["mcp", "--timeout", "300"]}
```

الاستدعاء الذي يتجاوز المهلة يعود بخطأ أداة (`isError: true`) يبدأ نصّه بـ`timeout:`، ويبقى الخادم يجيب ما بعده. وهذا ما أعاده خادم شُغِّل بـ`--timeout 2` على `measure` مع انتظار 20 ثانية:

```text
timeout: the `measure` tool did not finish in 2 s, the server's limit (`tastir mcp --timeout <seconds>`, 0 for none); the process it ran was stopped, with the browser it drove
```

- **`measure` و`repair`:** تُوقَف عمليتهما ومعها المتصفح. وإيقاف `repair` في منتصف الكتابة قد يترك نسخته ناقصة.
- **الأدوات الأخرى:** يكمل حسابها في الخلفية ويُهمل جوابه. وإن تراكم استدعاءان متروكان، رُفض التالي بخطأ يبدأ بـ`busy:` حتى ينتهيا.

## نسخ البروتوكول

`2025-11-25` و`2025-06-18` بمصافحة `initialize`، و`2026-07-28` بلا حالة.

وقد جُرِّب الخادم بأدواته الست مع عميلَي MCP الرسميين، `@modelcontextprotocol/sdk` 1.32.2 و`@modelcontextprotocol/client` 2.5.0. ويعيد السكربت `scripts/surface-verify.sh` هذه التجربة.
