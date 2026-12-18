import {Directive, HostBinding, Input} from '@angular/core';

@Directive({selector: '[appHighlight]'})
export class HighlightDirective {
  @Input()
  set appHighlight(value: string) {
    this.color = value || 'yellow';
  }

  @HostBinding('style.background')
  get background(): string {
    return this.color;
  }

  private color = 'yellow';
}
