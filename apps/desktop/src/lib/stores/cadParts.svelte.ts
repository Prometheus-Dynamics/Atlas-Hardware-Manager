// The one "CAD cameras" switch: whether the robot's CAD shows its own camera parts instead of our boards standing in
// them. Every view that draws the team's robot reads and sets it, so the views agree.
export const cadParts = $state({ shown: false });
