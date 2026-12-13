// Settings: the frame (a list of panes, one pane at a time), groups of rows, and the meter the
// usage panes draw windows with. Rows themselves are the composites' SettingsRow.
export { SettingsFrame, type SettingsFrameProps, type SettingsNavGroup, type SettingsNavItem } from './SettingsFrame.tsx';
export { SettingsGroup, type SettingsGroupProps } from './SettingsGroup.tsx';
export { SettingsInset, SettingsInsetRow, SettingsInsetAdd, type SettingsInsetProps, type SettingsInsetRowProps, type SettingsInsetAddProps } from './SettingsInset.tsx';
export { SettingsCast, SettingsEmpty, SettingsFieldRow, SettingsInputRow, type SettingsCastProps, type SettingsEmptyProps, type SettingsFieldRowProps, type SettingsInputRowProps } from './SettingsCast.tsx';
export { SettingsItem, type SettingsItemProps } from './SettingsItem.tsx';
export { SettingsNote, type SettingsNoteProps } from './SettingsNote.tsx';
export { KeyClash, KeyRecorder, KeyRecorders, type KeyClashProps, type KeyRecorderProps } from './KeyRecorder.tsx';
export { SettingsBlock, type SettingsBlockProps } from './SettingsBlock.tsx';
export { Meter, StackedMeter, type MeterProps, type MeterSegment, type StackedMeterProps } from './Meter.tsx';
export { PlanAccount, PlanCompare, PlanList, type PlanAccountProps, type PlanCompareProps, type PlanWindowRow, type PlanWhereRow } from './PlanBudget.tsx';
export { SwitchSetting, SelectSetting, ChoiceSetting, type SettingSource, type SelectSettingProps, type ChoiceSettingProps, type ChoiceOption } from './SettingControls.tsx';
export { SettingsSignIn, type SettingsSignInProps, type SettingsSignInLabels } from './SettingsSignIn.tsx';
export { SettingsMasterDetail, type SettingsMasterDetailProps, type SettingsMasterItem } from './SettingsMasterDetail.tsx';
export { FOUND_MS, settingRow, useRevealSetting } from './reveal.ts';
