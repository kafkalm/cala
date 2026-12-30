import React from 'react';
import english from '../../i18n/locales/en.json';
import { uiText } from '../../i18n';
import { workspaceError } from '../../api/workspace';

export function pairingError(error: unknown) {
  const detail = workspaceError(error);
  if (detail.includes('Cala Mesh access denied')) return uiText('meshInviteBusy');
  const message = detail.replace(/^HTTP \d+[: ·]*/, '') || detail;
  const errors = [
    'pairingExpired',
    'pairingDigits',
    'pairingSelf',
    'pairingInviteInvalid',
    'pairingComputerUnavailable',
    'pairingUnavailable',
    'pairingThrottled',
    'connectionFailed',
  ] as const;
  const key = errors.find((key) => english[key] === message);
  return key ? uiText(key) : message;
}

export function PairingCodeCells({
  value,
  selection,
}: {
  value: string;
  selection?: { start: number; end: number };
}) {
  return (
    <div className="pairing-code-cells" dir="ltr">
      {Array.from({ length: 8 }, (_, index) => (
        <React.Fragment key={index}>
          {index === 4 && (
            <span className="pairing-code-separator" aria-hidden="true">
              –
            </span>
          )}
          <span
            className="pairing-code-cell"
            data-active={
              selection &&
              (selection.start === selection.end
                ? index === Math.min(selection.start, 7)
                : index >= selection.start && index < selection.end)
            }
          >
            {value[index] || ''}
          </span>
        </React.Fragment>
      ))}
    </div>
  );
}
