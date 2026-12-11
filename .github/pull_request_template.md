<!-- اكتب بالعربية أو بالإنجليزية · Write in Arabic or English -->

## ماذا يتغيّر، ولماذا · What changes, and why



<!-- إن كان له قضية: Closes #رقمها · If there is an issue: Closes #number -->

## الفحوص · Checks

<!-- علّم ما شغّلته فعلًا · Tick only what you actually ran -->

- [ ] `bash scripts/ci.sh`
- [ ] `bash scripts/conformance.sh` — إن تغيّر ناتج · if any output changed
- [ ] `bash scripts/probe.sh` — إن تغيّر المسبار · if the probe changed

## المطابقة والعربية · Conformance and Arabic

- [ ] تغيير السلوك له حالة مطابقة، أو وصفتُ أدناه الحالة التي يحتاجها · A behaviour change has a conformance case, or I describe below the one it needs
- [ ] ما يمسّ النص أو التخطيط اختُبر بالعربية · Anything touching text or layout is tested with Arabic
- [ ] التوثيق محدَّث بالعربية والإنجليزية، أو لا يلزم · Documentation is updated in Arabic and English, or none is needed

## ملاحظات · Notes

<!-- ما لم تختبره، وما تشك فيه · What you did not test, and what you are unsure of -->
