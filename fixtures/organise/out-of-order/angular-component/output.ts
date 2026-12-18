import {Component, EventEmitter, HostListener, Input, OnDestroy, OnInit, Output, computed, inject, input, signal} from '@angular/core';

import {OrderService} from './order.service';

@Component({
  selector: 'app-order-card',
  templateUrl: './order-card.component.html',
})
export class OrderCardComponent implements OnInit, OnDestroy {
  private readonly orders = inject(OrderService);

  @Input() title = '';
  readonly price = input(0);
  readonly id = input.required<string>();

  @Output() changed = new EventEmitter<boolean>();

  readonly open = signal(false);
  readonly total = computed(() => this.format(this.price()));
  private subscription?: {unsubscribe(): void};
  readonly width = signal(0);
  readonly started = Date.now();
  readonly elapsed = Date.now() - this.started;

  get label(): string {
    return `#${this.id()}`;
  }

  constructor() {
    console.log('created');
  }

  ngOnInit(): void {
    this.subscription = this.orders.watch(this.id()).subscribe();
  }

  ngOnDestroy(): void {
    this.subscription?.unsubscribe();
  }

  @HostListener('window:resize')
  onResize(): void {
    this.width.set(window.innerWidth);
  }

  toggle(): void {
    this.open.update((v) => !v);
    this.changed.emit(this.open());
  }

  private format(total: number): string {
    return total.toFixed(2);
  }
}
