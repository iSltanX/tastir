# خادم MCP: `tastir mcp`

[English](../en/mcp.md) · العربية · [فهرس الدليل](README.md)

خادم [Model Context Protocol](https://modelcontextprotocol.io) على الدخل والخرج القياسيين، يعطي الوكيل أفعال تسطير (Tastir) أدواتٍ.

## الإعداد

في إعداد عميل MCP، بمسارين مطلقين:

```json
{
  "mcpServers": {
    "tastir": {
      "command": "/path/to/tastir/target/release/tastir",
      "args": ["mcp"],
      "env": {"TASTIR_PROBE": "/path/to/tastir/probe/src/cli.ts"}
    }
  }
}
```

- `validate` و`plan` و`check` و`verify` لا تحتاج غير الملف التنفيذي.
- `measure` و`repair` تشغّلان [المسبار](probe.md)، فتحتاجان Node وChromium، ومعهما `TASTIR_PROBE`.
- المسارات النسبية تُحلّ من مجلد عمل الخادم، فالأَوْلى المطلقة. **إلا موضعين** لا يقبلان غير مسار نسبي داخل مجلد عمل الخادم، بلا `..`: `contract_out`، وخطوط النية المعطاة كائنًا في `intent`.

وللوكيل الذي يقرأ المهارات: [مهارة تسطير](../../../integrations/agent-skill/tastir/SKILL.md).

## الأدوات

| الأداة | ما تفعله | مدخلاتها الأساسية | تكتب ملفات؟ |
|---|---|---|---|
| `validate` | تتحقق من مستند: مشهد، أو عقد، أو نتائج، أو نية، أو ملف تعريفي، أو تقرير تخطيط | `document` أو `path` | لا |
| `plan` | تخطّط عقدًا من نية | `intent` أو `intent_path`، و`profile` أو `profile_path` | `contract_out` إن طُلب |
| `check` | تفحص مشهدًا بعقد | `scene` أو `scene_path`، و`contract` أو `contract_path`. و`format: "sarif"` اختياري | لا |
| `measure` | تقيس صفحة | `page` أو `fragment`. و`out` يحفظ المشهد كله | `out` و`screenshot` إن طُلبا |
| `repair` | تعدّل نسخة من صفحة وتعيد قياسها | `page`، ومعها `edits` أو `centers` أو `request` | نعم: النسخة المعدَّلة |
| `verify` | تقارن مشهدين | `before` أو `before_path`، و`after` أو `after_path` | لا |

مخطط مدخلات كل أداة مغلق: المعطى غير المعروف خطأ لا يُتجاهل. وتفاصيل المعطيات في `tools/list`.

**`repair` لا تكتب فوق صفحة المستخدم** إلا بـ`in_place: true`، وبعد قبول التعديل وحده. والتعديل المرفوض تبقى نسخته في `out` (افتراضها `<page>.repaired.html`) للمعاينة.

**القدرات التجريبية موسومة في أوصاف الأدوات** `plan` و`check` و`repair`، ليقرأها الوكيل قبل أن يعتمد عليها.

## مثال

رسالة في كل سطر. هذا استدعاء `check` على المشهد ذي الانحرافات الثلاثة، بميزانية 3000 بايت:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"demo","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check","arguments":{"scene_path":"examples/research/drift.scene.json","contract_path":"examples/research/template.contract.json","max_bytes":3000}}}
```

والجواب على الاستدعاء نتيجة أداة نصّها المستند. وهذا النص مختصرًا:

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

الخلاصة تعدّ النتائج كلها، و`omitted` يقول ما حُذف. [تفاصيل الميزانية](outputs.md#ميزانية-الحجم---max-bytes). والافتراضي في MCP **32768 بايتًا**، و`max_bytes: 0` يعيد المستند كاملًا.

## المهلة

لكل استدعاء أداة مهلة: **120 ثانية** افتراضًا، وتغيّرها بـ`--timeout`، والصفر بلا حد:

```json
{"command": "/path/to/tastir/target/release/tastir", "args": ["mcp", "--timeout", "300"]}
```

الاستدعاء الذي يتجاوزها يعود بخطأ أداة (`isError: true`) يبدأ نصّه بـ`timeout:`، والخادم يجيب الطلب التالي. وهذا ما أعاده خادم شُغّل بـ`--timeout 2` على `measure` مع انتظار 20 ثانية:

```text
timeout: the `measure` tool did not finish in 2 s, the server's limit (`tastir mcp --timeout <seconds>`, 0 for none); the process it ran was stopped, with the browser it drove
```

- **`measure` و`repair`:** تُوقَف عمليتهما ومعها المتصفح. والقتل في منتصف كتابة `repair` قد يترك نسخته ناقصة.
- **الأدوات الأخرى:** يُترك حسابها يكمل في الخلفية ويُهمل جوابه. وإن تراكم استدعاءان متروكان، رُفض التالي بخطأ يبدأ بـ`busy:` حتى ينتهيا.

## نسخ البروتوكول

`2025-11-25` و`2025-06-18` بمصافحة `initialize`، و`2026-07-28` بلا حالة.

وقد جُرّب الخادم بعميلَي MCP الرسميين، `@modelcontextprotocol/sdk` 1.32.2 و`@modelcontextprotocol/client` 2.5.0، بأدواته الست. ويُعاد ذلك بالسكربت `scripts/surface-verify.sh`.
