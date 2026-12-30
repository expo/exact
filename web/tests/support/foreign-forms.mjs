// Forms that another script adds to a page. Pressing the element with the text `press` posts
// `order=one`. Every startup script leaves these to the browser, so each suite presses them all.
const button = attributes => `<button name="order" value="one"${attributes}>Send</button>`;

export const foreignForms = [
  {press: 'Send', markup: `<form method="post">${button('')}</form>`},
  {press: 'Send', markup: `<form>${button(' formmethod="post"')}</form>`},
  {press: 'Send', markup: `<form id="order" method="post"></form>${button(' form="order"')}`},
  {press: 'Send', markup: `<form id="order"></form>${button(' form="order" formmethod="post"')}`},
  {press: 'Label', markup: `<label for="send">Label</label><form>${button(' id="send" formmethod="post"')}</form>`},
  {press: 'Label', markup: `<form id="order" method="post"></form><label>Label ${button(' form="order"')}</label>`},
  {press: 'Label', markup: `<form id="order"></form><label>Label ${button(' form="order" formmethod="post"')}</label>`},
];
