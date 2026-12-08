// Family View: the PIN of an account is unlocked on every new web session. Everything it needs from main.js arrives through `ctx`;
// the names it still gives back are returned at the end.

module.exports = function init(ctx) {
  const { accountData, accountName, accounts, log } = ctx;

  // ================== FAMILY VIEW PIN ==================
  // The PIN is unlocked on every new web session (see steamEngine webSession). When it is changed in Settings the
  // running session is unlocked again right away.
  function applyParentalPin(steamID) {
    const s = accounts.get(steamID);
    const pin = accountData(steamID).parentalPin || '';
    if (!s || !s.engine) return;
    s.engine.parentalPin = pin;
    if (!pin || !s.engine.cookies) return;
    s.engine.unlockParental(pin)
      .then(() => { s.engine.parentalState = 'unlocked'; log('info', `[${accountName(steamID)}] Family View unlocked`); })
      .catch((e) => { s.engine.parentalState = 'rejected'; log('warn', `[${accountName(steamID)}] Family View PIN: ${(e && e.message) || 'rejected'}`); });
  }




  return { applyParentalPin };
};
