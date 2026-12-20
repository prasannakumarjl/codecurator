import * as React from 'react';

type BadgeProps = { label: string };

const AnimatedView = createAnimated(View);

function BadgeInternal({ label }: BadgeProps) {
  return <Glow tint={label} />;
}

export const Badge = BadgeInternal;

const css = String.raw;

const CLASS_NAME = `badge-glow`;

const GLOW_CSS = css`
  .${CLASS_NAME} { opacity: 0; }
`;

const Glow = ({ tint }: { tint: string }) => {
  return <style>{GLOW_CSS}{tint}</style>;
};
