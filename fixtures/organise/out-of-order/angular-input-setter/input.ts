import {Directive, HostBinding, Input} from '@angular/core';

@Directive({selector: '[appHighlight]'})
export class HighlightDirective {
  @HostBinding('style.background')
  get background(): string {
    return this.color;
  }

  private color = 'yellow';

  @Input()
  set appHighlight(value: string) {
    this.color = value || 'yellow';
  }
}
