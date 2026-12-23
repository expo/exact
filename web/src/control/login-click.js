e=>{
  const button=e.target;
  if(!button.matches?.('form>button[hidden][type=submit]'))return;
  e.stopPropagation();
  if(button.getRootNode().activeElement!==button.previousElementSibling)e.preventDefault();
}
