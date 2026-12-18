// 单一可见消费者。图表仅向原账户控制器提供生命周期回调，
// 不将仓位、订阅通道、凭据或私有订阅令牌放在窗口或公共事件总线上。
let current, reconcile;
export function attachChartSubscriber(sync) { reconcile = sync; }
export function chartSubscriber() { return current; }

export function requestChart(subscriber) {
  if (current === subscriber) return;
  current = subscriber;
  reconcile?.();
}
