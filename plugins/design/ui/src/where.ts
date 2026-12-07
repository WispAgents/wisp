// whereOf's words in the user's language, for the notes on screen (the stage's list, the tray); the notes the agent
// reads keep model.ts's English.
import type { WhereWords } from './model.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export const whereWords = (): WhereWords => ({
  element: t('design.where.element'),
  area: (size) => t('design.where.area', { size }),
  near: (what) => t('design.where.near', { what }),
  drawing: t('design.where.drawing'),
  page: (path) => t('design.where.page', { path }),
});
