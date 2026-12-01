import React from 'react';
import {CircleDashed, Diamond, CheckCircle2} from 'lucide-react';
import {boardStage, type Topic} from './topic';
import type {Appearance} from '../../useAppearance';
import type {Topics} from './useTopics';
import {ChoicePicker} from '../../ui/ChoicePicker';

interface Props {
  appearance:Appearance;
  renderTasks?:(card:Topic)=>React.ReactNode;
  renderCard?:(card:Topic)=>React.ReactNode;
  topics:Pick<Topics,'mobileLane'|'setMobileLane'|'filteredCards'>;
}
export function TopicBoard({appearance,topics,renderCard,renderTasks}:Props){
  const {t}=appearance;
  const columns=[{id:'EXECUTING',label:t('boardWorking'),Icon:CircleDashed},{id:'HITL',label:t('boardNeedsYou'),Icon:Diamond},{id:'SHIPPED',label:t('boardDone'),Icon:CheckCircle2}];
  return <main className="board-viewport scrollbar-thin">
    <div className="stage-picker"><ChoicePicker hideLabel label={t('boardStage')} value={boardStage(topics.mobileLane)} onChange={topics.setMobileLane} items={columns.map(col=>({value:col.id,label:col.label}))}/></div>
    <div className="stage-grid">{columns.map(({id,label,Icon})=>{
      const cards=topics.filteredCards.filter(card=>boardStage(card.column)===id);
      return <section key={id} data-stage={id} data-current={boardStage(topics.mobileLane)===id} className="stage-column min-w-0 flex flex-col overflow-hidden">
        <header className="stage-heading"><Icon size={19}/><h2>{label}</h2><span className="stage-count">{cards.length}</span></header>
        <div className="stage-cards flex-1 overflow-y-auto space-y-3 scrollbar-thin">{cards.map(card=>renderCard?.(card)||<article className="content-card topic-group" key={card.id}><h3>{card.titleKey?t(card.titleKey):card.title}</h3>{renderTasks?.(card)}</article>)}</div>
      </section>;
    })}</div>
  </main>;
}
