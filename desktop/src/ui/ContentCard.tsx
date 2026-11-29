import React from 'react';

interface Props {
  children: React.ReactNode;
  onClick?: React.MouseEventHandler<HTMLDivElement>;
  variant?: 'default' | 'idea' | 'hitl';
  className?: string;
}

export function ContentCard({ children, onClick, variant = 'default', className = '' }: Props) {
  return (
    <div onClick={onClick} data-variant={variant} className={`content-card relative overflow-hidden ${className}`}>
      {children}
    </div>
  );
}
