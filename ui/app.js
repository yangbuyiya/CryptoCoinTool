const { invoke } = window.__TAURI__.core;
const symbol = document.querySelector('#symbol');
const price = document.querySelector('#price');
const change = document.querySelector('#change');
const next = document.querySelector('#next');
const minimizeSample = document.querySelector('#minimize-sample');
const error = document.querySelector('#error');
let step = 0;

function renderQuote(quote) {
  symbol.textContent = quote.symbol;
  price.textContent = quote.price;
  change.textContent = quote.change;
  change.dataset.negative = String(!quote.change.startsWith('+'));
  error.textContent = '';
}

async function showQuote() {
  next.disabled = true;
  try {
    const quote = await invoke('sample_quote', { step });
    renderQuote(quote);
    step += 1;
  } catch (failure) {
    error.textContent = `无法读取模拟行情：${failure}`;
  } finally {
    next.disabled = false;
  }
}

next.addEventListener('click', showQuote);
minimizeSample.addEventListener('click', async () => {
  try {
    await invoke('minimize_with_sample', { step });
    step += 1;
  } catch (failure) {
    error.textContent = `无法最小化窗口：${failure}`;
  }
});
window.__TAURI__.event.listen('sample-quote', ({ payload }) => renderQuote(payload))
  .then(showQuote)
  .catch((failure) => { error.textContent = `无法订阅模拟行情：${failure}`; });
