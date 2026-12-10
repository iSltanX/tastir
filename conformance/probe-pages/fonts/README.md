# خطوط صفحة `webfonts`

خطا ويب بصيغتين غير الصيغة الخام، لاختبار قراءة هوية الخط من بايتاته (جدول `name` داخل WOFF وWOFF2). كلاهما من خطّي IBM Plex المرخّصين بـ SIL Open Font License 1.1، ونص الترخيص في [`../../fonts/Plex-OFL.txt`](../../fonts/Plex-OFL.txt).

| الملف | SHA-256 | المصدر |
|---|---|---|
| `IBMPlexSans-Regular.woff` | `74c737acf336d3356aacba3aac79145241f29c732d901fdba3ce0e3188bea6a1` | محوَّل من `../../fonts/IBMPlexSans-Regular.otf` بـ fontTools 4.69.1 (`flavor = "woff"`)، بلا تغيير في الخط |
| `IBMPlexSansArabic-Regular.woff2` | `2ad7c4ddf500799e7b9bcca10ad187c7bc639522a899bcf631d0b13fed5da7f6` | نسخة حرفية من `research/archive/visual-geometry/sources/hyperglot/tests/plex-4.0.2/IBM-Plex-Sans-Arabic/fonts/complete/otf/IBMPlexSansArabic-Regular.woff2` (Plex 4.0.2) |

وصفحة `webfonts.html` تحمل ثالثًا مضمَّنًا في `data:` URL: مجموعة جزئية من `../../fonts/IBMPlexSans-Regular.otf`، فيها حروف عبارة «Font from a data URL.» وحدها (18 حرفًا، 4052 بايتًا).

**وهي نسخة معدَّلة من الخط،** فلا تحمل اسمه المحجوز «Plex» في رخصة OFL، ولا اسم مشروع:

| الموضع | القيمة |
|---|---|
| `name` 1 و4، وFullName وFamilyName في CFF | `Probe Data Subset` |
| `name` 3 و6، وFontName في CFF | `ProbeDataSubset` |
| SHA-256 | `5ebeef4927c7caa7f98debc34c3b96481ee4c864dad00aa9bb7fa3fe88247252` |

ويبقى فيها ما تشترطه الرخصة: حق النشر (`name` 0، وCopyright في CFF)، وإشعار العلامة (`name` 7). والاسم PostScript مختلف عن ملف WOFF، فيُطابَق كل وجه بملفه.

**البناء:** `research/.venv/bin/python -I conformance/probe-pages/fonts/make_data_subset.py` من جذر المستودع، بـfontTools 4.69.1. يقتطع الحروف بخصائص التخطيط كلها وأسماء الخط كلها، ثم يغيّر الأسماء أعلاه، ويثبّت `head.modified` على قيمة الخط المصدر، فيعطي البايتات نفسها في كل بناء. ثم يكتب الخط في الصفحة، ويطبع بصمته وجدول `name`. وتعيد اختبارات المسبار حساب البصمة من الصفحة.

**التاريخ:** كانت تحمل قبل [ADR-0021](../../../docs/adr/0021-rename-to-tastir.md) اسم المشروع الأول، وبقي فيها الاسم 3 وأسماء CFF من الخط الأصلي (`IBMPlexSans`). وأُعيد بناؤها بالوصفة نفسها: البناء المعاد بلا تغيير الأسماء يطابق القديمة في كل جدول إلا الأسماء وتاريخ التعديل في `head`.
