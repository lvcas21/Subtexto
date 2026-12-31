// Panel for work that replaces the open project: importing, retrying, restoring.
// The stage is a live region; the percentage stays outside so it is not read aloud.
export function setupActivity() {
  const $ = id => document.getElementById(id);
  const panel = $('activity');
  let onCancel = null, onRetry = null, held = false;
  // Disabling the focused button drops the focus to the page.
  const hasFocus = () => panel.contains(document.activeElement) || (held && document.activeElement === document.body);

  function setStage(text) {
    if ($('activity-stage').textContent !== text) $('activity-stage').textContent = text;
  }
  function update({stage, progress = null, cancellable = Boolean(onCancel)}) {
    const known = typeof progress === 'number';
    setStage(stage);
    $('activity-percent').textContent = known ? Math.floor(progress) + '%' : '';
    if (known) $('activity-bar').value = progress;
    else $('activity-bar').removeAttribute('value');
    if (!cancellable && document.activeElement === $('activity-cancel')) held = true;
    $('activity-cancel').disabled = !cancellable;
  }
  function start({title, stage, cancel = null, focused = false}) {
    // The button that started this is about to be hidden or disabled.
    onCancel = cancel; onRetry = null; held = focused || hasFocus();
    panel.classList.remove('error');
    $('activity-title').textContent = title;
    $('activity-bar').hidden = false;
    $('activity-cancel').hidden = !cancel;
    $('activity-retry').hidden = $('activity-close').hidden = true;
    panel.hidden = false;
    update({stage});
  }
  // Without closable, the notice stays while the editor is locked.
  function fail(message, retry, {closable = true} = {}) {
    const focused = hasFocus();
    onCancel = null; onRetry = retry;
    panel.classList.add('error');
    setStage(message);
    $('activity-percent').textContent = '';
    $('activity-bar').hidden = $('activity-cancel').hidden = true;
    $('activity-retry').hidden = false;
    $('activity-close').hidden = !closable;
    if (focused) $('activity-retry').focus();
  }
  // Returns whether the panel had the focus, so the caller can place it.
  function finish() {
    const focused = hasFocus();
    onCancel = onRetry = null;
    panel.hidden = true;
    return focused;
  }
  $('activity-cancel').addEventListener('click', () => {
    if (!onCancel) return;
    update({stage:'Cancelando…', cancellable:false});
    onCancel();
  });
  $('activity-retry').addEventListener('click', () => onRetry?.());
  $('activity-close').addEventListener('click', () => { finish(); $('import-button').focus(); });
  return {start, update, fail, finish};
}
