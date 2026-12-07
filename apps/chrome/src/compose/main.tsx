// compose.html: the composer and then the corner card, in the frame the picker puts on the page.
import '@wisp/ui/styles';
import '@wisp/ui/styles/float';
import { render } from 'solid-js/web';
import { App } from './App.tsx';

const root = document.getElementById('app');
if (root) render(() => <App />, root);
