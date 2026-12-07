// popup.html: what the toolbar button opens.
import '@wisp/ui/styles';
// the pairing code's look (OneTimeCode), as on a computer's sign-in
import '@wisp/ui/styles/computers';
// the popup's width (data-surface='popup')
import '@wisp/ui/styles/float';
import { render } from 'solid-js/web';
import { Popup } from './Popup.tsx';

const root = document.getElementById('app');
if (root) render(() => <Popup />, root);
