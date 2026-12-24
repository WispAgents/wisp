// compose.html: the composer, and the card that follows its task.
import { render } from 'solid-js/web';
import { CONTROLS, PAGES, TOKENS, wear } from '../look.ts';
import { App } from './App.tsx';

wear(document, TOKENS, CONTROLS, PAGES);
const root = document.getElementById('app');
if (root) render(() => <App />, root);
