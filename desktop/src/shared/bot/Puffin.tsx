import light from './puffin.svg';
import dark from './puffin-dark.svg';

export function Puffin({ size = 32 }: { size?: number }) {
  return (
    <span className="bot-mark" style={{ width: size, height: size }} aria-hidden="true">
      <img alt="" src={light} draggable={false} />
      <img alt="" src={dark} draggable={false} />
    </span>
  );
}
