import { uiText } from '../../i18n';
import { defaultSpaceIcon } from '../../api/workspace';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { highlighted, useGoTo, type GoToProps } from '../../shared/navigation/useGoTo';

import { Modal } from '../../ui/Modal';
import { Search, Folder, Layers, ArrowUpRight, Plus, X } from 'lucide-react';

export function GoTo(props: GoToProps) {
  const { space, close } = props;
  const { query, updateQuery, term, command, names, inputProps, projectPicker, renderResults, openForm } = useGoTo(
    props,
    { rowHeight: 66 },
  );
  const label = uiText('commandSearch');
  const input = <input {...inputProps} autoFocus aria-label={label} placeholder={label} />;
  return (
    <Modal className="goto-dialog duo-goto" aria-label={label} onClose={close}>
      <div className="goto-search">
        <Search size={19} />
        {input}
        {query && (
          <button
            aria-label={uiText('clear')}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => updateQuery('')}
          >
            <X size={16} />
          </button>
        )}
      </div>

      <div className="goto-body">
        <div className="goto-scope">
          <span>
            <span aria-hidden="true" className="space-icon">
              {space.icon || defaultSpaceIcon}
            </span>
            <span>{space.name}</span>
          </span>
          <div className="goto-project-control">
            <ChoicePicker {...projectPicker} triggerStyle="capsule" />
          </div>
          <button className="duo-close" aria-label={uiText('dismissProject')} onClick={close}>
            <X size={18} />
          </button>
        </div>
        {renderResults(command ? uiText('actions') : term ? uiText('results') : uiText('recent'), (item, state) => {
          const Icon = item.kind === 'project' ? Folder : item.kind === 'topic' ? Layers : ArrowUpRight;
          return (
            <>
              <Icon size={18} />
              <span className="goto-copy">
                <strong title={item.title}>{highlighted(item.title, term)}</strong>

                <small>{item.snippet ? highlighted(item.snippet, term) : names[item.kind] + ' · ' + item.context}</small>
              </span>
              {item.status && (
                <span
                  className="goto-status"
                  data-state={
                    item.archived
                      ? 'archived'
                      : state === uiText('boardDone')
                        ? 'done'
                        : state === uiText('boardNeedsYou')
                          ? 'attention'
                          : 'working'
                  }
                >
                  {state}
                </span>
              )}
            </>
          );
        })}
        {!command && (
          <footer className="goto-footer">
            <button onMouseDown={(e) => e.preventDefault()} onClick={() => openForm(query)}>
              <Plus size={16} /> {uiText('newTopic')}
              {query.trim() && <span className="duo-query">「{query.trim()}」</span>}
            </button>
          </footer>
        )}
      </div>
    </Modal>
  );
}
