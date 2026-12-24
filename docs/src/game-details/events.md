# Events and Time System

Galactic War operates on a sophisticated event-driven system that manages all game activities in real-time. Understanding how events work is crucial for effective gameplay and strategic planning.

## Time System Overview

### Ticks

The fundamental unit of time in Galactic War is the **tick**:

- 1 tick = 1 second of real time
- All game calculations happen in discrete tick intervals
- Events are scheduled and processed at specific tick times
- Production rates are calculated per hour (3600 ticks)

### Real-Time Gameplay

Elapsed time matters even when nobody is viewing a system. When game logic
updates a system to the current tick, it applies due construction events and
calculates resource production. The server does not run a simulation loop for
every system each second.

## Event System

### Event Types

**Construction Events**

- Building and upgrading structures
- Duration varies by structure type and level
- Consumes resources when started
- Activates structure when completed

**Future: Fleet Events**

- Ship movement between systems
- Fleet arrivals and departures
- Combat resolution
- Colonization attempts

### Event Processing

When a system advances to a later tick, it processes events due by that tick
in order of completion time and leaves later events queued.

### Event Information

Players can view scheduled events for their systems:

- **Event Type** - What will happen (currently construction)
- **Completion Time** - When the event will complete
- **Associated Structure** - Which structure is involved (if any)
- **Expected Outcome** - What will happen when the event completes

## Resource Production Mechanics

Production is calculated from elapsed ticks, not from scheduled events.
The game sums each resource's hourly rate across structures and adds the
units produced since the last update, up to the storage limit.

### Storage Limits

Resource production respects storage capacity:

- Production that exceeds storage capacity is lost
- Players must manage storage expansion
- Storage Depots increase capacity

## Construction Mechanics

### Construction Process

Building and upgrading follows a specific timeline:

1. **Resource Check** - Verify sufficient resources available
2. **Resource Consumption** - Resources deducted immediately
3. **Construction Event Scheduled** - Event created with completion time
4. **Waiting Period** - Construction time elapses
5. **Completion** - The next system update at or after the due tick applies the upgrade

### Construction Time Calculation

Construction duration depends on:

- **Structure Type** - Different base construction times
- **Level** - Higher levels take longer (exponential scaling)
- **Galaxy Configuration** - Base time and the cost multiplier for that structure

Formula: `Time = Base_Time × Multiplier^(Level-1)`

### Construction Limit

Each system can have one construction project underway at a time.

## Strategic Implications

### Timing Considerations

**Resource Management**

- Plan production cycles around construction needs
- Ensure storage capacity before major production upgrades
- Time resource gathering with planned construction projects

**Construction Scheduling**

- Consider construction times when planning expansion
- Higher-level structures require significant time investment
- Balance immediate needs vs. long-term benefits

**Event Coordination**

- Multiple events completing simultaneously can overwhelm storage
- Plan ahead for periods of high resource consumption

### Future Event System Expansions

**Fleet Travel Time**

- Fleets will take time to travel between systems
- Distance affects travel duration
- Strategic positioning becomes important

**Research Projects**

- Technology research will use the event system
- Long-term research projects spanning days or weeks
- Research completion unlocks new capabilities

**Diplomatic Events**

- Alliance proposals and responses
- Treaty negotiations with time limits
- Coordinated alliance actions

**Combat Events**

- Fleet arrival notifications
- Battle resolution timing
- Defensive preparation windows

The event system provides the foundation for all these future features while maintaining the current smooth gameplay experience.
