import { ArticleList, IssueLabel, type Article, type Issue } from '@/components/publications';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function IssuePage({
    journal,
    issue,
    articles,
}: {
    journal: Journal;
    issue: Issue | null;
    articles: Article[];
}) {
    return (
        <JournalLayout journal={journal} title={issue?.issue_title ?? 'Current issue'}>
            <h1 className="font-serif text-5xl">{issue?.issue_title ?? 'Current issue'}</h1>
            {issue ? (
                <>
                    <p className="mt-3 text-muted-foreground">
                        <IssueLabel issue={issue} />
                    </p>
                    <p className="mt-5 max-w-3xl whitespace-pre-wrap">{issue.description}</p>
                    <h2 className="mb-5 mt-10 font-serif text-3xl">Articles</h2>
                    <ArticleList articles={articles} emptyMessage="No published articles in this issue." />
                </>
            ) : (
                <p className="mt-5 text-muted-foreground">No issue has been published yet.</p>
            )}
        </JournalLayout>
    );
}
