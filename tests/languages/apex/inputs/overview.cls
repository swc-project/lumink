public with sharing class TaskPlanner {
    @AuraEnabled
    public static Integer postpone(Id ownerId) {
        Date today = Date.today();
        // Move the oldest overdue tasks first.
        List<Task> overdue = [
            SELECT Id, ActivityDate FROM Task
            WHERE OwnerId = :ownerId AND IsClosed = false AND ActivityDate < :today
            ORDER BY ActivityDate ASC LIMIT 100
        ];

        for (Task job : overdue) {
            job.ActivityDate = today.addDays(1);
        }
        update overdue;
        return overdue.size();
    }
}
