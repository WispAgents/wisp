// popup.html: what the toolbar button opens.
import { render } from 'solid-js/web';
import { CONTROLS, PAGES, TOKENS, wear } from '../look.ts';
import { Popup } from './Popup.tsx';

wear(document, TOKENS, CONTROLS, PAGES);
const root = document.getElementById('app');
if (root) render(() => <Popup />, root);
