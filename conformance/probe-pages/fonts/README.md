# خطوط صفحة `webfonts`

خطا ويب بصيغتين غير الصيغة الخام، لاختبار قراءة هوية الخط من بايتاته (جدول `name` داخل WOFF وWOFF2). كلاهما من خطّي IBM Plex المرخّصين بـ SIL Open Font License 1.1، ونص الترخيص في [`../../fonts/Plex-OFL.txt`](../../fonts/Plex-OFL.txt).

| الملف | SHA-256 | المصدر |
|---|---|---|
| `IBMPlexSans-Regular.woff` | `74c737acf336d3356aacba3aac79145241f29c732d901fdba3ce0e3188bea6a1` | محوَّل من `../../fonts/IBMPlexSans-Regular.otf` بـ fontTools 4.69.1 (`flavor = "woff"`)، بلا تغيير في الخط |
| `IBMPlexSansArabic-Regular.woff2` | `2ad7c4ddf500799e7b9bcca10ad187c7bc639522a899bcf631d0b13fed5da7f6` | نسخة حرفية من `research/archive/visual-geometry/sources/hyperglot/tests/plex-4.0.2/IBM-Plex-Sans-Arabic/fonts/complete/otf/IBMPlexSansArabic-Regular.woff2` (Plex 4.0.2) |

وصفحة `webfonts.html` تحمل ثالثًا مضمَّنًا في `data:` URL: مجموعة جزئية (حروف عبارة «Font from a data URL» فقط، 4 كيلوبايت) من `IBMPlexSans-Regular.otf` أُعيدت تسميتها `LuteaDataSubset` حتى لا يتشابه اسم PostScript مع ملف WOFF.
