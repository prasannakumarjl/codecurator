import * as React from 'react';

const AnimatedView = createAnimated(View);

const css = String.raw;

const CLASS_NAME = `badge-glow`;

const Glow = ({ tint }: { tint: string }) => {
  return <style>{GLOW_CSS}{tint}</style>;
};

const GLOW_CSS = css`
  .${CLASS_NAME} { opacity: 0; }
`;

export const Badge = BadgeInternal;

type BadgeProps = { label: string };

function BadgeInternal({ label }: BadgeProps) {
  return <Glow tint={label} />;
}
