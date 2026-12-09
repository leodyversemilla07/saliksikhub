import { ArticleList, type Article } from '@/components/publications';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function Search({
    journal,
    articles,
    term,
    page,
    lastPage,
}: {
    journal: Journal;
    articles: Article[];
    term: string;
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Search articles">
            <h1 className="mb-5 font-serif text-5xl">Search articles</h1>
            {term && <p className="mb-6 text-muted-foreground">Results for “{term}”</p>}
            <ArticleList
                articles={articles}
                emptyMessage={
                    term ? 'No matching articles on this page.' : 'Enter a title, author, or keyword to search.'
                }
            />
            <PageNavigation
                page={page}
                lastPage={lastPage}
                url={(next) => `/search?${new URLSearchParams({ q: term, page: String(next) })}`}
            />
        </JournalLayout>
    );
}
