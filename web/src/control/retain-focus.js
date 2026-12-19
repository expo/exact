r.addEventListener('pointerdown',event=>{
  const target=event.target,button=target.closest?.('[data-exact-retain-focus]');
  if(button&&r.contains(button)&&!target.isContentEditable&&!target.closest('input,textarea,select'))
    event.preventDefault();
},true);
