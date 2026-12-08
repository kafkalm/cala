import {mobileHost} from './mobileHost';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
export const workspaceApi:WorkspaceApi=(action,args)=>window.calaSpaces?window.calaSpaces(action,args):mobileHost(action,args);
