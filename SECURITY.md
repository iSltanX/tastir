# سياسة الأمان · Security policy

[العربية](#العربية) · [English](#english)

## العربية

### الإبلاغ عن ثغرة

**لا تفتح قضية عامة.** أبلغ عنها في بلاغ خاص: من تبويب **Security** في المستودع، ثم **Report a vulnerability**، أو من [هذا الرابط](https://github.com/iSltanX/tastir/security/advisories/new). ولا يرى البلاغ إلا أنت ومن يدير المستودع.

واذكر فيه:

- الإصدار أو الالتزام الذي جرّبته، ونظام التشغيل.
- طريقة الاستعمال: سطر الأوامر، أو خادم MCP، أو Python، أو `@tastir/core`، أو المسبار.
- خطوات إعادة المشكلة، ومعها أصغر ملف يُظهرها.
- ما يستطيعه من يستغلها.

### ما ينبغي أن تعرفه وأنت تستعمل تسطير

- **القياس يشغّل الصفحة.** `measure` و`repair` يفتحان الصفحة في Chromium ويشغّلان سكربتاتها، **وChromium يعمل بعزله (sandbox) افتراضيًّا.** والعزل يحدّ أثر صفحة عدائية ولا يلغيه، فقِس الصفحة التي لا تثق بها في بيئة معزولة إن استطعت، كحاوية أو جهاز افتراضي. وحيث لا تسمح البيئة بالعزل (حاوية Docker بلا امتيازات، أو Ubuntu 23.10 وما بعدها) يفشل القياس ويقول ذلك. ويطفئه `TASTIR_PROBE_NO_SANDBOX=1` صراحةً، ويُقال في كل تشغيل إنه مطفأ.
- **خادم MCP يقرأ الملفات ويكتبها بصلاحيات من شغّله،** بالمسارات التي يرسلها العميل. فلا تصله بعميل لا تثق به.

---

## English

### Reporting a vulnerability

**Do not open a public issue.** Report it privately: open the repository's **Security** tab and choose **Report a vulnerability**, or use [this link](https://github.com/iSltanX/tastir/security/advisories/new). Only you and the people who manage the repository can see the report.

Please include:

- The version or commit you tried, and your operating system.
- How you used Tastir: the command line, the MCP server, Python, `@tastir/core`, or the probe.
- Steps to reproduce, with the smallest file that shows the problem.
- What someone exploiting it could do.

### What to know when you use Tastir

- **Measuring runs the page.** `measure` and `repair` open the page in Chromium and run its scripts, **and Chromium runs with its sandbox by default.** The sandbox limits what a hostile page can do but does not remove the risk, so measure a page you do not trust in an isolated environment if you can, such as a container or a virtual machine. Where the environment cannot give Chromium a sandbox (a Docker container without privileges, or Ubuntu 23.10 and later), measuring fails and says so. `TASTIR_PROBE_NO_SANDBOX=1` turns it off explicitly, and every run then says it is off.
- **The MCP server reads and writes files with the permissions of whoever started it,** at the paths the client sends. Do not connect it to a client you do not trust.
