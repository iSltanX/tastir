// R1: is data collection open? Edited by Sultan only, after he approves PREREGISTRATION.md.
//
// Until `approved` is true and `contact` is set, the app refuses every session that is not a
// simulation (?simulation=1): no human data can be collected with the draft protocol.
// When approving, also set `preregistration` to the approved file's commit and SHA-256, e.g.
// "research/r1/PREREGISTRATION.md @ <commit> sha256:<hash>"; every exported session records it.
window.R1_COLLECTION = {
  approved: false,
  contact: null,          // how participants reach Sultan to ask or withdraw (shown in the consent text)
  preregistration: null,
};
