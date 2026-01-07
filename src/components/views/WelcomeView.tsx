/**
 * Welcome View
 * 
 * Google Blue themed dashboard for project management.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import FolderOpenOutlinedIcon from '@mui/icons-material/FolderOpenOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import AddIcon from '@mui/icons-material/Add';

export function WelcomeView() {
  const { projects, openProject } = useProjectStore();
  const { openNewProjectModal } = useUIStore();

  // Sort projects by modified date
  const recentProjects = [...projects]
    .sort((a, b) => new Date(b.modified_at).getTime() - new Date(a.modified_at).getTime());

  return (
    <div className="h-full flex flex-col bg-white text-[#202124] p-8">
      {/* Main Content Area */}
      <div className="flex-1 max-w-5xl mx-auto w-full flex flex-col">
          
          {/* Header & Actions */}
          <div className="flex items-center justify-between mb-8">
            <h1 className="text-2xl font-normal text-[#202124] mt-2">Projects</h1>
            <div className="flex gap-3">
              <button
                onClick={() => {/* TODO: open file dialog */}}
                className="flex items-center gap-2 px-4 py-2 border border-[#DADCE0] text-[#5F6368] rounded-full text-sm font-medium hover:bg-[#F1F3F4] transition-colors"
              >
                <FolderOpenOutlinedIcon sx={{ fontSize: 18 }} />
                <span>Open</span>
              </button>
              <button
                onClick={openNewProjectModal}
                className="flex items-center gap-2 px-4 py-2 bg-[#1A73E8] text-white rounded-full text-sm font-medium hover:bg-[#1557B0] transition-colors shadow-sm"
              >
                <AddIcon sx={{ fontSize: 18, color: 'white' }} />
                <span>New Project</span>
              </button>
            </div>
          </div>

          {/* Project Table */}
          <div className="flex-1 bg-white rounded-2xl border border-[#DADCE0] overflow-hidden">
            {/* Table Header */}
            <div className="grid grid-cols-[1fr_200px_150px_150px] gap-4 px-8 py-4 bg-[#F8F9FA] border-b border-[#DADCE0] text-xs font-medium text-[#5F6368] uppercase tracking-wide">
              <div>Name</div>
              <div>Languages</div>
              <div>Progress</div>
              <div className="text-right">Modified</div>
            </div>

            {/* Project List */}
            <div className="divide-y divide-[#E8EAED]">
              {recentProjects.length === 0 ? (
                <div className="flex flex-col items-center justify-center py-24 text-[#5F6368]">
                  <DescriptionOutlinedIcon sx={{ fontSize: 48, opacity: 0.3 }} className="mb-4 text-[#1A73E8]" />
                  <p className="text-base font-medium text-[#202124]">No projects yet</p>
                  <p className="text-sm mt-1 text-[#80868B]">Create your first project to get started</p>
                  <button
                    onClick={openNewProjectModal}
                    className="mt-6 flex items-center gap-2 px-5 py-2.5 bg-[#1A73E8] text-white rounded-full text-sm font-medium hover:bg-[#1557B0] transition-colors shadow-sm"
                  >
                    <AddIcon sx={{ fontSize: 18, color: 'white' }} />
                    <span>Create Project</span>
                  </button>
                </div>
              ) : (
                recentProjects.map((project) => {
                  const progressPercent = project.stats.total_segments > 0
                    ? (project.stats.translated_segments / project.stats.total_segments) * 100
                    : 0;
                  
                  return (
                    <button
                      key={project.id}
                      onClick={() => openProject(project.id)}
                      className="w-full grid grid-cols-[1fr_200px_150px_150px] gap-4 px-8 py-5 text-left hover:bg-[#F8F9FA] transition-colors"
                    >
                      {/* Name */}
                      <div className="flex items-center gap-3">
                        <div className="w-10 h-10 rounded-lg bg-[#D2E3FC] flex items-center justify-center">
                          <DescriptionOutlinedIcon sx={{ fontSize: 20 }} className="text-[#1A73E8]" />
                        </div>
                        <div>
                          <div className="font-medium text-[#202124]">{project.name}</div>
                          <div className="text-xs text-[#80868B]">{project.stats.total_segments} segments</div>
                        </div>
                      </div>

                      {/* Languages */}
                      <div className="flex items-center">
                        <span className="px-2 py-1 bg-[#F1F3F4] rounded text-xs font-medium text-[#5F6368]">
                          {project.source_lang} → {project.target_lang}
                        </span>
                      </div>

                      {/* Progress */}
                      <div className="flex items-center gap-3">
                        <div className="flex-1 h-2 bg-[#E8EAED] rounded-full overflow-hidden">
                          <div 
                            className="h-full bg-[#1A73E8] rounded-full"
                            style={{ width: `${progressPercent}%` }}
                          />
                        </div>
                        <span className="text-xs font-medium text-[#5F6368] w-10">
                          {progressPercent.toFixed(0)}%
                        </span>
                      </div>

                      {/* Modified */}
                      <div className="flex items-center justify-end text-sm text-[#80868B]">
                        {new Date(project.modified_at).toLocaleDateString()}
                      </div>
                    </button>
                  );
                })
              )}
            </div>
          </div>
      </div>
    </div>
  );
}
