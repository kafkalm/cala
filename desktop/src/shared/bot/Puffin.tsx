import light from '@assets/shared/bot/puffin.svg';
import dark from '@assets/shared/bot/puffin-dark.svg';

export function Puffin({ size = 32 }: { size?: number }) {
  return (
    <span className="bot-mark" style={{ width: size, height: size }} aria-hidden="true">
      <img alt="" src={light} draggable={false} />
      <img alt="" src={dark} draggable={false} />
    </span>
  );
}

export function BotBadge({ count }: { count: number }) {
  return count > 0 ? (
    <strong className="bot-unread" key={count} aria-hidden="true">
      {count > 99 ? '99+' : count}
    </strong>
  ) : null;
}
