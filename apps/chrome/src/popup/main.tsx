// popup.html: what the toolbar button opens.
import { render } from 'solid-js/web';
import { CONTROLS, PAGES, wear } from '../look.ts';
import { Popup } from './Popup.tsx';

wear(document, CONTROLS, PAGES);
const root = document.getElementById('app');
if (root) render(() => <Popup />, root);
