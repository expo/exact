# Recipe: a component that needs a timer

A component may declare a `task`, as it declares its own state and actions, when it is used
outside every `if`, `for`, `match` arm, tab panel and route screen. Each use runs its own
timer and writes its own state. A capsule a held finger charges keeps its task with its view
([timers](timers.md) has the rest):

```contract
component App
  view
    column padding=16 gap=12
      Capsule()

component Capsule
  state charge = 0
  state holding = false
  task charging when holding
    every(16, step)
  action step
    charge = min(100, charge + 2)
  action hold(on: bool)
    holding = on
  view
    column gap=8
      button pointerdown=hold(true) pointerup=hold(false) testId="capsule"
        text (charge < 100 ? "Hold to charge" : "Charged")
      progress value=charge max=100
```

```contract-test
test "a hold charges the capsule, and letting go stops it"
  tap "capsule" drag 0 0 hold 400
  expect text "capsule" == "Hold to charge"
  clock +500
  tap "capsule" drag 0 0 hold 1000
  expect text "capsule" == "Charged"
```

A use inside a region is refused (`syntax-child-request-place`): a timer fires outside the
region's frame, so it cannot reach the state that region's instance owns. There the task, the
state that gates it and the actions that set that state move to the root, and the component
takes the state and the actions as props:

```contract
component App
  state charge = 0
  state holding = false
  state open = true
  task charging when open && holding
    every(16, step)
  action step
    charge = min(100, charge + 2)
  action hold(on: bool)
    holding = on
  view
    column padding=16 gap=12
      if open:
        Gauge(charge=charge, down=hold(true), up=hold(false))

component Gauge
  props
    charge: number
    down: action
    up: action
  view
    button pointerdown=down pointerup=up testId="gauge"
      text (charge < 100 ? "Hold to charge" : "Charged")
```
