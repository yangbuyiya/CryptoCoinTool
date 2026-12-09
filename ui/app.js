const { invoke } = window.__TAURI__.core;
const symbol = document.querySelector('#symbol');
const price = document.querySelector('#price');
const change = document.querySelector('#change');
const next = document.querySelector('#next');
const error = document.querySelector('#error');
let step = 0;

async function showQuote() {
  next.disabled = true;
  try {
    const quote = await invoke('sample_quote', { step });
    symbol.textContent = quote.symbol;
    price.textContent = quote.price;
    change.textContent = quote.change;
    change.dataset.negative = String(!quote.change.startsWith('+'));
    error.textContent = '';
    step += 1;
  } catch (failure) {
    error.textContent = `无法读取模拟行情：${failure}`;
  } finally {
    next.disabled = false;
  }
}

next.addEventListener('click', showQuote);
showQuote();
